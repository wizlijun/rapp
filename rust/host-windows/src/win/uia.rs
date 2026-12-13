//! UI Automation focus chain, password-field detection, and cover dismissal on a dedicated COM MTA thread (Task 9).
//!
//! Privacy: only reads bounding rectangles, control types, native window handles, and `CurrentIsPassword`;
//! the one name read is a menu item's, under a press, to tell whether it is "Paste" (SF-261212-06): compared and
//! dropped, never kept or sent. Never reads values or text content.

use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rapp_host_core::clock::Clock;
use rapp_host_core::focus::{PanelMiss, Query};
use rapp_host_core::geometry::{Point, Rect};
use rapp_host_core::platform::{ControlOps, RawWindow};
use rapp_host_core::query::QueryDeadline;
use rapp_host_core::session::menu_paste::is_paste_title;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
};

use crate::appid::{is_never_close, same_app};
use crate::classify::{explorer_window_counts, is_system_surface};
use crate::helper::client::HelperSlot;
use crate::ids::window_id;
use crate::roles::{role, UIA_MENU_ITEM};
use crate::win::displays::{enumerate_monitors, pixel_rect_to_points, point_to_physical, PixelRect};
use crate::win::lock;
use crate::win::windows::{
    close_window, hwnd_class_name, hwnd_pid, is_pid_elevated, resolve_window_owner,
    top_level_hwnd_at, UAC_COVER_BUNDLE, UAC_COVER_PID,
};

const MAX_DEPTH: usize = 40;
/// The whole "is this a Paste menu item" check gets this long; later is "not paste" (SF-261212-06).
const PASTE_ITEM_BUDGET: Duration = Duration::from_millis(150);
/// Ancestors looked at above the element under the press.
const PASTE_ITEM_CLIMB: usize = 3;

enum UiaReq {
    FocusChain {
        query: Query,
        window_id: u32,
        budget: Duration,
        reply: Sender<Result<Vec<Rect>, PanelMiss>>,
    },
    SecureFocus {
        reply: Sender<bool>,
    },
    FocusSignature {
        reply: Sender<Option<u64>>,
    },
    PasteItem {
        at: Point,
        deadline: Instant,
        reply: Sender<bool>,
    },
    Shutdown,
}

fn uia_worker(rx: std::sync::mpsc::Receiver<UiaReq>) {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let uia: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok();
    let walker: Option<IUIAutomationTreeWalker> =
        uia.as_ref().and_then(|u| unsafe { u.ControlViewWalker() }.ok());

    while let Ok(req) = rx.recv() {
        match req {
            UiaReq::Shutdown => break,
            UiaReq::FocusChain { query, window_id: target_win_id, budget, reply } => {
                let res = match (&uia, &walker) {
                    (Some(u), Some(w)) => {
                        read_focus_chain(u, w, &query, target_win_id, Instant::now() + budget)
                    }
                    _ => Err(PanelMiss::Blocked),
                };
                let _ = reply.send(res);
            }
            UiaReq::SecureFocus { reply } => {
                let secure = uia
                    .as_ref()
                    .and_then(|u| unsafe { u.GetFocusedElement() }.ok())
                    .and_then(|el| unsafe { el.CurrentIsPassword() }.ok())
                    .is_some_and(|b| b.as_bool());
                let _ = reply.send(secure);
            }
            UiaReq::PasteItem { at, deadline, reply } => {
                let paste = match (&uia, &walker) {
                    (Some(u), Some(w)) => paste_item_at(u, w, at, deadline),
                    _ => false,
                };
                let _ = reply.send(paste);
            }
            UiaReq::FocusSignature { reply } => {
                let sig = uia
                    .as_ref()
                    .and_then(|u| unsafe { u.GetFocusedElement() }.ok())
                    .map(element_signature);
                let _ = reply.send(sig);
            }
        }
    }

    drop(walker);
    drop(uia);
    if com_ok {
        unsafe { CoUninitialize() };
    }
}

fn element_signature(el: IUIAutomationElement) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    if let Ok(hwnd) = unsafe { el.CurrentNativeWindowHandle() } {
        mix(&mut h, hwnd.0 as u64);
    }
    if let Ok(ct) = unsafe { el.CurrentControlType() } {
        mix(&mut h, ct.0 as u64);
    }
    if let Ok(rc) = unsafe { el.CurrentBoundingRectangle() } {
        mix(&mut h, rc.left as u64);
        mix(&mut h, rc.top as u64);
        mix(&mut h, rc.right as u64);
        mix(&mut h, rc.bottom as u64);
    }
    h
}

fn read_focus_chain(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    query: &Query,
    target_win_id: u32,
    deadline: Instant,
) -> Result<Vec<Rect>, PanelMiss> {
    if Instant::now() >= deadline {
        return Err(PanelMiss::Blocked);
    }
    let monitors = enumerate_monitors();
    let start: IUIAutomationElement = match query {
        Query::Keyboard => unsafe { uia.GetFocusedElement() }.map_err(|_| PanelMiss::Blocked)?,
        Query::Pointer(pt) | Query::Follow(pt) => {
            let (px, py) = point_to_physical(*pt, &monitors);
            unsafe { uia.ElementFromPoint(POINT { x: px, y: py }) }
                .map_err(|_| PanelMiss::Blocked)?
        }
    };

    // An elevated target immediately returns Blocked so host-core falls back to the whole window.
    if let Ok(pid) = unsafe { start.CurrentProcessId() } {
        if pid > 0 && is_pid_elevated(pid as u32) {
            return Err(PanelMiss::Blocked);
        }
    }

    let mut rects = Vec::new();
    let mut cur = start;
    for _ in 0..MAX_DEPTH {
        if Instant::now() >= deadline {
            return Err(PanelMiss::Blocked);
        }
        let Ok(rc) = (unsafe { cur.CurrentBoundingRectangle() }) else {
            break;
        };
        let px = PixelRect { left: rc.left, top: rc.top, right: rc.right, bottom: rc.bottom };
        if px.width() > 0 && px.height() > 0 {
            rects.push(pixel_rect_to_points(px, &monitors));
        }

        let is_target_window = unsafe { cur.CurrentNativeWindowHandle() }
            .ok()
            .is_some_and(|h| !h.0.is_null() && window_id(h.0 as usize) == target_win_id);
        let is_window_role = unsafe { cur.CurrentControlType() }
            .ok()
            .is_some_and(|ct| role(ct.0) == "AXWindow");
        if is_target_window || is_window_role {
            break;
        }

        match unsafe { walker.GetParentElement(&cur) } {
            Ok(parent) => cur = parent,
            Err(_) => break,
        }
    }

    if rects.is_empty() {
        Err(PanelMiss::Blocked)
    } else {
        Ok(rects)
    }
}

/// Whether `at` (global points) is on an enabled "Paste" menu item: from the element under it up through at most
/// `PASTE_ITEM_CLIMB` ancestors, the first menu item decides (enabled, and its name a paste title). Past
/// `deadline` the answer is no.
fn paste_item_at(uia: &IUIAutomation, walker: &IUIAutomationTreeWalker, at: Point, deadline: Instant) -> bool {
    let monitors = enumerate_monitors();
    let (px, py) = point_to_physical(at, &monitors);
    let Ok(mut cur) = (unsafe { uia.ElementFromPoint(POINT { x: px, y: py }) }) else {
        return false;
    };
    for level in 0..=PASTE_ITEM_CLIMB {
        if Instant::now() >= deadline {
            return false;
        }
        let menu_item = unsafe { cur.CurrentControlType() }.ok().is_some_and(|ct| ct.0 == UIA_MENU_ITEM);
        if menu_item {
            let enabled = unsafe { cur.CurrentIsEnabled() }.ok().is_some_and(|b| b.as_bool());
            if !enabled || Instant::now() >= deadline {
                return false;
            }
            return unsafe { cur.CurrentName() }.ok().is_some_and(|name| is_paste_title(&name.to_string()));
        }
        if level == PASTE_ITEM_CLIMB {
            break;
        }
        match unsafe { walker.GetParentElement(&cur) } {
            Ok(parent) => cur = parent,
            Err(_) => break,
        }
    }
    false
}

/// `ControlOps` backed by the dedicated UI Automation thread.
pub struct WinControlOps {
    target_app: Option<String>,
    helper: Option<Arc<HelperSlot>>,
    locked_override: Option<bool>,
    tx: Sender<UiaReq>,
    last_focus_sig: Option<u64>,
}

impl WinControlOps {
    pub fn new(target_app: Option<String>) -> Self {
        Self::with_helper(target_app, None)
    }

    pub fn with_helper(target_app: Option<String>, helper: Option<Arc<HelperSlot>>) -> Self {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new()
            .name("rapp-host uia".into())
            .spawn(move || uia_worker(rx));
        Self { target_app, helper, locked_override: None, tx, last_focus_sig: None }
    }

    /// Test hook to force session lock state independent of the physical test machine.
    pub fn set_locked_override(&mut self, locked: Option<bool>) {
        self.locked_override = locked;
    }
}

impl Drop for WinControlOps {
    fn drop(&mut self) {
        let _ = self.tx.send(UiaReq::Shutdown);
    }
}

impl ControlOps for WinControlOps {
    fn focus_chain(
        &mut self,
        query: &Query,
        window: &RawWindow,
        deadline: QueryDeadline,
        clock: &dyn Clock,
    ) -> Result<Vec<Rect>, PanelMiss> {
        let Some(left_secs) = deadline.remaining(clock.now()) else {
            return Err(PanelMiss::Blocked);
        };
        let budget = Duration::from_secs_f64(left_secs.max(0.001));
        let (reply_tx, reply_rx) = channel();
        if self
            .tx
            .send(UiaReq::FocusChain {
                query: *query,
                window_id: window.id,
                budget,
                reply: reply_tx,
            })
            .is_err()
        {
            return Err(PanelMiss::Blocked);
        }
        match reply_rx.recv_timeout(budget) {
            Ok(res) => res,
            Err(_) => Err(PanelMiss::Blocked),
        }
    }

    fn keyboard_changed(&mut self) -> bool {
        let (reply_tx, reply_rx) = channel();
        if self.tx.send(UiaReq::FocusSignature { reply: reply_tx }).is_err() {
            return false;
        }
        let Ok(sig) = reply_rx.recv_timeout(Duration::from_millis(30)) else {
            return false;
        };
        if sig.is_some() && sig != self.last_focus_sig {
            self.last_focus_sig = sig;
            true
        } else {
            false
        }
    }

    fn secure_focus(&mut self) -> bool {
        let (reply_tx, reply_rx) = channel();
        if self.tx.send(UiaReq::SecureFocus { reply: reply_tx }).is_err() {
            return false;
        }
        reply_rx
            .recv_timeout(Duration::from_millis(40))
            .unwrap_or(false)
    }

    fn cover_at(&mut self, at: Point) -> Option<(i32, String, bool)> {
        let locked = self.locked_override.unwrap_or_else(lock::is_locked);
        let secure = if let Some(ref slot) = self.helper {
            if slot.is_connected() {
                slot.is_secure_desktop()
            } else {
                !lock::input_desktop_is_default()
            }
        } else {
            !lock::input_desktop_is_default()
        };
        if !locked && secure {
            return Some((UAC_COVER_PID, UAC_COVER_BUNDLE.to_string(), false));
        }
        let hwnd = top_level_hwnd_at(at)?;
        let class = hwnd_class_name(hwnd);
        if is_system_surface(&class) {
            return None;
        }
        let (pid, id) = resolve_window_owner(hwnd)?;
        if let Some(target) = self.target_app.as_deref() {
            if same_app(&id, target) {
                return None;
            }
        }
        let regular = !is_never_close(&id)
            && (!same_app(&id, "explorer.exe") || explorer_window_counts(&class));
        Some((pid as i32, id, regular))
    }

    fn paste_item_at(&mut self, at: Point) -> bool {
        let (reply_tx, reply_rx) = channel();
        let deadline = Instant::now() + PASTE_ITEM_BUDGET;
        if self.tx.send(UiaReq::PasteItem { at, deadline, reply: reply_tx }).is_err() {
            return false;
        }
        reply_rx.recv_timeout(PASTE_ITEM_BUDGET).unwrap_or(false)
    }

    fn close_cover(&mut self, pid: i32, at: Point) -> bool {
        if pid == UAC_COVER_PID || pid <= 0 {
            return false;
        }
        let Some(hwnd) = top_level_hwnd_at(at) else {
            return false;
        };
        let Some((actual_pid, id)) = resolve_window_owner(hwnd) else {
            return false;
        };
        if actual_pid as i32 != pid || is_never_close(&id) || is_pid_elevated(hwnd_pid(hwnd)) {
            return false;
        }
        close_window(hwnd)
    }
}
