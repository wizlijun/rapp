//! `Capture` trait implementations: `DesktopCapture` (Task 5) and `AppCapture` (Task 6).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rapp_host_core::platform::{Capture, Frame};
use rapp_host_core::protocol::{CanvasRect, WindowKind};
use windows::Win32::Foundation::HWND;

use crate::classify::kind;
use crate::compose::{compose, Layer};
use crate::helper::client::HelperSlot;
use crate::scale::downscale;
use crate::win::d3d::{Device, Pixels};
use crate::win::dda::{Lost, ScreenSource};
use crate::win::displays::{enumerate_monitors, find_monitor, monitor_for_pixel_rect, MonitorRecord, PixelRect};
use crate::win::lock;
use crate::win::wgc::WindowSession;
use crate::win::windows::{enumerate_windows, WindowEntry};

type LocalFrameFn = Box<dyn FnMut() -> Option<Pixels> + Send>;

enum LocalDesktopSource {
    Dda(Option<ScreenSource>),
    Stub { scale: f32, next: LocalFrameFn },
}

/// Whole-monitor capture backed by DXGI Desktop Duplication with automatic display-change rebuild,
/// plus automatic fallback to `secure-helper` frames when on a secure desktop in system mode.
pub struct DesktopCapture {
    display_id: u32,
    local: LocalDesktopSource,
    helper: Option<Arc<HelperSlot>>,
    helper_client_id: Option<usize>,
    helper_capturing: bool,
    helper_seq: u64,
    last_scale: f32,
    last_region: Option<CanvasRect>,
    last_density: f32,
    last_pixels: Option<Pixels>,
}

fn is_access_denied(err: &str) -> bool {
    err.contains("0x80070005")
}

impl DesktopCapture {
    pub fn open(display_id: u32) -> Result<Self, String> {
        Self::open_with_helper(display_id, None)
    }

    pub fn open_with_helper(
        display_id: u32,
        helper: Option<Arc<HelperSlot>>,
    ) -> Result<Self, String> {
        let mon = find_monitor(Some(display_id))
            .ok_or_else(|| format!("display {display_id} not found"))?;
        // On a locked or secure desktop (e.g. Winlogon/UAC), DXGI `DuplicateOutput` from a user
        // process always returns `E_ACCESSDENIED (0x80070005)`. Defer opening local DDA so `frame()`
        // can hand off to `secure-helper` in system mode, or report `screenLocked(true)` cleanly in
        // user mode and lazily rebuild once unlocked.
        let source = if lock::is_locked() || lock::is_secure_desktop_not_locked() {
            None
        } else {
            match ScreenSource::open(display_id) {
                Ok(src) => Some(src),
                Err(e)
                    if is_access_denied(&e)
                        || lock::is_locked()
                        || lock::is_secure_desktop_not_locked() =>
                {
                    None
                }
                Err(e) => return Err(e),
            }
        };
        Ok(Self {
            display_id,
            local: LocalDesktopSource::Dda(source),
            helper,
            helper_client_id: None,
            helper_capturing: false,
            helper_seq: 0,
            last_scale: mon.scale,
            last_region: None,
            last_density: 0.0,
            last_pixels: None,
        })
    }

    /// Test constructor pairing a deterministic local frame producer with a real/fake `HelperSlot`.
    pub fn with_stub_and_helper(
        display_id: u32,
        scale: f32,
        next: LocalFrameFn,
        helper: Arc<HelperSlot>,
    ) -> Self {
        Self {
            display_id,
            local: LocalDesktopSource::Stub { scale, next },
            helper: Some(helper),
            helper_client_id: None,
            helper_capturing: false,
            helper_seq: 0,
            last_scale: scale,
            last_region: None,
            last_density: 0.0,
            last_pixels: None,
        }
    }

    fn rebuild(&mut self) -> Result<(), String> {
        let secure_now = self.wants_helper_frames()
            || lock::is_locked()
            || lock::is_secure_desktop_not_locked();
        let LocalDesktopSource::Dda(ref mut slot) = self.local else {
            return Ok(());
        };
        *slot = None;
        if secure_now {
            return Ok(());
        }
        let mut last_err = String::from("monitor unavailable");
        // Plan D Task 5: reopen up to 1 s, 5 tries.
        for attempt in 0..5 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(200));
            }
            if lock::is_locked() || lock::is_secure_desktop_not_locked() {
                return Ok(());
            }
            match ScreenSource::open(self.display_id) {
                Ok(src) => {
                    *slot = Some(src);
                    return Ok(());
                }
                Err(e) => {
                    if is_access_denied(&e) {
                        // Transitioning into a lock/UAC desktop: leave slot empty so the next tick
                        // switches to helper frames (system mode) or freezes cleanly (user mode).
                        return Ok(());
                    }
                    last_err = e;
                }
            }
        }
        Err(format!("capture stopped: {last_err}"))
    }

    fn monitor_scale(&mut self, allow_cached: bool) -> Result<f32, String> {
        match &self.local {
            LocalDesktopSource::Stub { scale, .. } => Ok(*scale),
            LocalDesktopSource::Dda(_) => match find_monitor(Some(self.display_id)) {
                Some(m) => {
                    self.last_scale = m.scale;
                    Ok(m.scale)
                }
                None if allow_cached && self.last_scale > 0.0 => Ok(self.last_scale),
                None => Err("capture stopped: display disconnected".to_string()),
            },
        }
    }

    fn wants_helper_frames(&self) -> bool {
        let Some(ref slot) = self.helper else {
            return false;
        };
        if slot.is_connected() {
            // When connected, the helper is authoritative for `Desktop { name != Default }`.
            slot.is_secure_desktop()
        } else {
            lock::is_locked() || lock::is_secure_desktop_not_locked()
        }
    }
}

impl Drop for DesktopCapture {
    fn drop(&mut self) {
        if self.helper_capturing {
            if let Some(ref slot) = self.helper {
                if let Some(c) = slot.get() {
                    let _ = c.set_capture(self.display_id, false);
                }
            }
        }
    }
}

impl Capture for DesktopCapture {
    fn frame(
        &mut self,
        region: CanvasRect,
        density: f32,
        wait: Duration,
    ) -> Result<Option<Frame>, String> {
        let params_changed = self.last_region != Some(region)
            || (self.last_density - density).abs() > f32::EPSILON;

        // System mode on a secure desktop (lock screen, UAC, CAD): switch to helper frames.
        if self.wants_helper_frames() {
            // Release any user-side DXGI duplicator before the helper duplicates the display.
            if let LocalDesktopSource::Dda(ref mut local_slot) = self.local {
                *local_slot = None;
            }
            let slot = self.helper.as_ref().unwrap();
            let Some(client) = slot.get_or_connect() else {
                return Ok(None);
            };
            let client_id = Arc::as_ptr(&client) as usize;
            if self.helper_client_id != Some(client_id) {
                // Fresh helper connection starts frame numbering at 1.
                self.helper_client_id = Some(client_id);
                self.helper_seq = 0;
                self.helper_capturing = false;
            }
            if !self.helper_capturing {
                if client.set_capture(self.display_id, true).is_ok() {
                    self.helper_capturing = true;
                } else {
                    return Ok(None);
                }
            }
            let fresh = match client.wait_frame(self.display_id, self.helper_seq, wait) {
                Ok(Some((seq, px))) => {
                    self.helper_seq = seq;
                    self.last_pixels = Some(px);
                    true
                }
                Ok(None) => false,
                Err(_) => {
                    self.helper_capturing = false;
                    return Ok(None);
                }
            };
            if !fresh && !params_changed {
                return Ok(None);
            }
            let scale = self.monitor_scale(true)?;
            let Some(full) = self.last_pixels.as_ref() else {
                return Ok(None);
            };
            self.last_region = Some(region);
            self.last_density = density;
            return crop_and_scale(full, region, scale, density).map(Some);
        }

        // Back on Default desktop: stop helper capture if it was running.
        if self.helper_capturing {
            if let Some(ref slot) = self.helper {
                if let Some(c) = slot.get() {
                    let _ = c.set_capture(self.display_id, false);
                }
            }
            self.helper_capturing = false;
        }

        // User mode on lock screen or UAC secure desktop: freeze on last frame.
        if self.helper.is_none() && (lock::is_locked() || lock::is_secure_desktop_not_locked()) {
            return Ok(None);
        }

        let fresh = match &mut self.local {
            LocalDesktopSource::Stub { next, .. } => {
                if let Some(px) = next() {
                    self.last_pixels = Some(px);
                    true
                } else {
                    false
                }
            }
            LocalDesktopSource::Dda(_) => {
                if matches!(self.local, LocalDesktopSource::Dda(None)) {
                    self.rebuild()?;
                }
                let LocalDesktopSource::Dda(ref mut slot) = self.local else {
                    unreachable!()
                };
                if let Some(src) = slot.as_mut() {
                    match src.next(wait) {
                        Ok(Some(px)) => {
                            self.last_pixels = Some(px.clone());
                            true
                        }
                        Ok(None) => false,
                        Err(Lost::Rebuild) => {
                            self.rebuild()?;
                            if let LocalDesktopSource::Dda(Some(ref mut src2)) = self.local {
                                if let Ok(Some(px)) = src2.next(Duration::from_millis(50)) {
                                    self.last_pixels = Some(px.clone());
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        Err(Lost::Gone(reason)) => {
                            return Err(format!("capture stopped: {reason}"));
                        }
                    }
                } else {
                    // Still locked or on a secure desktop: wait cleanly without ending the session.
                    false
                }
            }
        };

        if !fresh && !params_changed {
            return Ok(None);
        }
        let scale = self.monitor_scale(false)?;
        let Some(full) = self.last_pixels.as_ref() else {
            return Ok(None);
        };

        self.last_region = Some(region);
        self.last_density = density;

        crop_and_scale(full, region, scale, density).map(Some)
    }
}

/// Crops `region` (in display points) from a monitor-sized `full` pixel buffer and downscales to `density`.
fn crop_and_scale(
    full: &Pixels,
    region: CanvasRect,
    mon_scale: f32,
    density: f32,
) -> Result<Frame, String> {
    let eff_scale = if mon_scale > 0.0 { mon_scale } else { 1.0 };
    let eff_density = density.min(eff_scale).max(0.25);

    let sx0 = ((region.x * eff_scale).floor() as isize).clamp(0, full.width as isize) as usize;
    let sy0 = ((region.y * eff_scale).floor() as isize).clamp(0, full.height as isize) as usize;
    let sx1 = (((region.x + region.w) * eff_scale).ceil() as isize)
        .clamp(sx0 as isize, full.width as isize) as usize;
    let sy1 = (((region.y + region.h) * eff_scale).ceil() as isize)
        .clamp(sy0 as isize, full.height as isize) as usize;

    let crop_w = sx1.saturating_sub(sx0).max(1).min(full.width);
    let crop_h = sy1.saturating_sub(sy0).max(1).min(full.height);
    let sx0 = sx0.min(full.width.saturating_sub(crop_w));
    let sy0 = sy0.min(full.height.saturating_sub(crop_h));

    let dst_w = ((region.w * eff_density).round() as usize).clamp(1, crop_w);
    let dst_h = ((region.h * eff_density).round() as usize).clamp(1, crop_h);

    let start_off = sy0 * full.stride + sx0 * 4;
    let src_slice = &full.bgra[start_off..];
    let mut scaled = downscale(src_slice, crop_w, crop_h, full.stride, dst_w, dst_h)
        .ok_or_else(|| "downscale failed".to_string())?;
    for px in scaled.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }

    Ok(Frame {
        bgra: scaled,
        width: dst_w,
        height: dst_h,
        bytes_per_row: dst_w * 4,
        region,
    })
}

/// Per-window WGC capture composited back-to-front onto one canvas, with on-demand DDA popup crops (Task 6).
pub struct AppCapture {
    app_id: String,
    helper: Option<Arc<HelperSlot>>,
    device: Option<(u32, Device)>,
    sessions: HashMap<u32, WindowSession>,
    screen_source: Option<(u32, ScreenSource)>,
    last_popup_at: Option<Instant>,
    last_sig: Vec<(u32, PixelRect, u64)>,
    last_region: Option<CanvasRect>,
    last_density: f32,
}

impl AppCapture {
    pub fn new(app_id: String) -> Self {
        Self::with_helper(app_id, None)
    }

    pub fn with_helper(app_id: String, helper: Option<Arc<HelperSlot>>) -> Self {
        Self {
            app_id,
            helper,
            device: None,
            sessions: HashMap::new(),
            screen_source: None,
            last_popup_at: None,
            last_sig: Vec::new(),
            last_region: None,
            last_density: 0.0,
        }
    }

    fn ensure_device(&mut self, display_id: u32) -> Result<&Device, String> {
        let rebuild = self.device.as_ref().is_none_or(|(id, _)| *id != display_id);
        if rebuild {
            // Drop old WGC sessions tied to the previous D3D device.
            self.sessions.clear();
            let (dev, _) = Device::for_monitor(display_id)?;
            self.device = Some((display_id, dev));
        }
        Ok(&self.device.as_ref().unwrap().1)
    }

    fn pick_session_monitor<'a>(
        windows: &[WindowEntry],
        monitors: &'a [MonitorRecord],
    ) -> Option<&'a MonitorRecord> {
        let largest = windows.iter().max_by_key(|w| {
            i64::from(w.extended_px.width()) * i64::from(w.extended_px.height())
        });
        if let Some(w) = largest {
            if let Some(m) = monitor_for_pixel_rect(w.extended_px, monitors) {
                return Some(m);
            }
        }
        monitors.iter().find(|m| m.main).or_else(|| monitors.first())
    }
}

impl Capture for AppCapture {
    fn frame(
        &mut self,
        region: CanvasRect,
        density: f32,
        wait: Duration,
    ) -> Result<Option<Frame>, String> {
        let helper_secure = self.helper.as_ref().is_some_and(|s| s.is_secure_desktop());
        if lock::is_locked() || lock::is_secure_desktop_not_locked() || helper_secure {
            return Ok(None);
        }
        let monitors = enumerate_monitors();
        let all_windows = enumerate_windows(Some(&self.app_id));
        let Some(mon) = Self::pick_session_monitor(&all_windows, &monitors).cloned() else {
            self.sessions.clear();
            return Ok(None);
        };

        // Keep only windows whose centre lies on the session's monitor.
        let on_mon: Vec<WindowEntry> = all_windows
            .into_iter()
            .filter(|w| {
                monitor_for_pixel_rect(w.extended_px, &monitors)
                    .is_some_and(|m| m.id == mon.id)
            })
            .collect();

        // Separate decorated windows (per-window WGC) from menus/tooltips/popups (screen crop).
        let mut decorated = Vec::new();
        let mut popups = Vec::new();
        for w in on_mon {
            match kind(&w.facts) {
                WindowKind::Normal | WindowKind::Dialog | WindowKind::Floating => decorated.push(w),
                WindowKind::Menu | WindowKind::Tooltip | WindowKind::Popover | WindowKind::Sheet => {
                    popups.push(w)
                }
            }
        }

        // Drop WGC sessions for windows that left the list or raised Closed.
        let live_decorated: HashSet<u32> = decorated.iter().map(|w| w.id).collect();
        self.sessions
            .retain(|id, sess| live_decorated.contains(id) && !sess.is_closed());

        // Open WGC sessions for newly appeared decorated windows.
        if !decorated.is_empty() {
            let dev = self.ensure_device(mon.id)?.clone();
            for w in &decorated {
                if let std::collections::hash_map::Entry::Vacant(e) = self.sessions.entry(w.id) {
                    let hwnd = HWND(w.hwnd as *mut std::ffi::c_void);
                    if let Ok(sess) = WindowSession::open(hwnd, &dev) {
                        e.insert(sess);
                    }
                }
            }
        }

        // Open ScreenSource lazily for menus/tooltips/popups; close 2 s after the last popup goes.
        let mut popup_fresh = false;
        if !popups.is_empty() {
            self.last_popup_at = Some(Instant::now());
            let need_open = self.screen_source.as_ref().is_none_or(|(id, _)| *id != mon.id);
            if need_open {
                self.screen_source = ScreenSource::open(mon.id).ok().map(|s| (mon.id, s));
            }
            if let Some((_, src)) = self.screen_source.as_mut() {
                match src.next(Duration::from_millis(5)) {
                    Ok(Some(_)) => popup_fresh = true,
                    Ok(None) => {}
                    Err(Lost::Rebuild) => {
                        self.screen_source = ScreenSource::open(mon.id).ok().map(|s| (mon.id, s));
                    }
                    Err(Lost::Gone(_)) => {
                        self.screen_source = None;
                    }
                }
            }
        } else if self
            .last_popup_at
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.screen_source = None;
            self.last_popup_at = None;
        }

        let current_sig = |sessions: &HashMap<u32, WindowSession>| -> Vec<(u32, PixelRect, u64)> {
            let mut sig = Vec::with_capacity(decorated.len() + popups.len());
            for w in &decorated {
                let seq = sessions.get(&w.id).map_or(0, WindowSession::seq);
                sig.push((w.id, w.extended_px, seq));
            }
            for w in &popups {
                sig.push((w.id, w.extended_px, 0));
            }
            sig
        };

        let params_changed = self.last_region != Some(region)
            || (self.last_density - density).abs() > f32::EPSILON;

        let mut sig = current_sig(&self.sessions);
        if sig == self.last_sig && !params_changed && !popup_fresh {
            // Wait briefly for any active WGC session to deliver a new frame.
            let deadline = Instant::now() + wait;
            while Instant::now() < deadline {
                if let Some(first) = decorated.first().and_then(|w| self.sessions.get(&w.id)) {
                    let prev_seq = first.seq();
                    let step = deadline
                        .saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(10));
                    if !step.is_zero() {
                        let _ = first.wait_next(prev_seq, step);
                    }
                } else {
                    break;
                }
                sig = current_sig(&self.sessions);
                if sig != self.last_sig {
                    break;
                }
            }
            if sig == self.last_sig {
                return Ok(None);
            }
        }

        // Region in monitor-relative physical pixels.
        let eff_scale = if mon.scale > 0.0 { mon.scale } else { 1.0 };
        let eff_density = density.min(eff_scale).max(0.25);

        let rx0 = ((region.x * eff_scale).floor() as i32).clamp(0, mon.pixels.width());
        let ry0 = ((region.y * eff_scale).floor() as i32).clamp(0, mon.pixels.height());
        let rx1 = (((region.x + region.w) * eff_scale).ceil() as i32).clamp(rx0, mon.pixels.width());
        let ry1 = (((region.y + region.h) * eff_scale).ceil() as i32).clamp(ry0, mon.pixels.height());
        let canvas_w = (rx1 - rx0).max(1) as usize;
        let canvas_h = (ry1 - ry0).max(1) as usize;

        // Gather pixel buffers back-to-front (EnumWindows returns front-to-back, so iterate in reverse).
        struct OwnedLayer {
            x: i32,
            y: i32,
            width: usize,
            height: usize,
            bgra: Vec<u8>,
            stride: usize,
            opaque: bool,
        }
        let mut owned: Vec<OwnedLayer> = Vec::with_capacity(decorated.len() + popups.len());

        // 1. Decorated windows back-to-front.
        for w in decorated.iter().rev() {
            let Some(sess) = self.sessions.get(&w.id) else {
                continue;
            };
            let Some((_, px)) = sess.latest_pixels() else {
                // Plan D Task 6: a window with no picture yet is left out, not painted black.
                continue;
            };
            // Crop invisible border: WGC captures the window rect, while extended_px is the visible rect.
            let crop_x = (w.extended_px.left - w.window_px.left).max(0) as usize;
            let crop_y = (w.extended_px.top - w.window_px.top).max(0) as usize;
            let avail_w = px.width.saturating_sub(crop_x);
            let avail_h = px.height.saturating_sub(crop_y);
            let want_w = (w.extended_px.width().max(0) as usize).min(avail_w);
            let want_h = (w.extended_px.height().max(0) as usize).min(avail_h);
            if want_w == 0 || want_h == 0 {
                continue;
            }
            let start = crop_y * px.stride + crop_x * 4;
            let cropped = px.bgra[start..].to_vec();
            let lx = (w.extended_px.left - mon.pixels.left) - rx0;
            let ly = (w.extended_px.top - mon.pixels.top) - ry0;
            owned.push(OwnedLayer {
                x: lx,
                y: ly,
                width: want_w,
                height: want_h,
                bgra: cropped,
                stride: px.stride,
                opaque: true,
            });
        }

        // 2. Menus / tooltips / popups back-to-front (cropped from ScreenSource).
        if !popups.is_empty() {
            if let Some(screen_px) = self.screen_source.as_ref().and_then(|(_, s)| s.latest()) {
                for w in popups.iter().rev() {
                    let sx0 = (w.extended_px.left - mon.pixels.left).clamp(0, screen_px.width as i32) as usize;
                    let sy0 = (w.extended_px.top - mon.pixels.top).clamp(0, screen_px.height as i32) as usize;
                    let sx1 = (w.extended_px.right - mon.pixels.left).clamp(sx0 as i32, screen_px.width as i32) as usize;
                    let sy1 = (w.extended_px.bottom - mon.pixels.top).clamp(sy0 as i32, screen_px.height as i32) as usize;
                    let pw = sx1.saturating_sub(sx0);
                    let ph = sy1.saturating_sub(sy0);
                    if pw == 0 || ph == 0 {
                        continue;
                    }
                    let start = sy0 * screen_px.stride + sx0 * 4;
                    owned.push(OwnedLayer {
                        x: (w.extended_px.left - mon.pixels.left) - rx0,
                        y: (w.extended_px.top - mon.pixels.top) - ry0,
                        width: pw,
                        height: ph,
                        bgra: screen_px.bgra[start..].to_vec(),
                        stride: screen_px.stride,
                        opaque: true,
                    });
                }
            }
        }

        if owned.is_empty() && !decorated.is_empty() {
            // Wait for the first WGC frame rather than emitting a blank black frame.
            return Ok(None);
        }

        let layers: Vec<Layer<'_>> = owned
            .iter()
            .map(|l| Layer {
                x: l.x,
                y: l.y,
                width: l.width,
                height: l.height,
                bgra: &l.bgra,
                stride: l.stride,
                opaque: l.opaque,
            })
            .collect();

        let composed = compose(canvas_w, canvas_h, &layers);
        let dst_w = ((region.w * eff_density).round() as usize).clamp(1, canvas_w);
        let dst_h = ((region.h * eff_density).round() as usize).clamp(1, canvas_h);
        let scaled = downscale(&composed, canvas_w, canvas_h, canvas_w * 4, dst_w, dst_h)
            .ok_or_else(|| "app compose downscale failed".to_string())?;

        self.last_sig = sig;
        self.last_region = Some(region);
        self.last_density = density;

        Ok(Some(Frame {
            bgra: scaled,
            width: dst_w,
            height: dst_h,
            bytes_per_row: dst_w * 4,
            region,
        }))
    }
}
