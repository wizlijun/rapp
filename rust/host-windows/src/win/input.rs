//! Win32 input injection (`SendInput`), surrogate-safe Unicode delivery, modifier tracking, and UIPI pre-check (Task 7, Probe H5).

use std::sync::Arc;

use rapp_host_core::geometry::Point;
use rapp_host_core::platform::InputOps;
use rapp_host_core::protocol::{MouseButton, MouseKind};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MOUSEINPUT,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, VIRTUAL_KEY, VK_RETURN, VK_TAB,
};

use crate::helper::client::HelperSlot;
use crate::helper::proto::ToHelper;
use crate::keymap::{is_secure_attention, mods_for, scan_for, Scan};
use crate::scrollmap::ScrollAcc;
use crate::win::displays::{enumerate_monitors, point_to_physical, virtual_screen_pixels};
use crate::win::svc::{self, Resident};
use crate::win::windows::{hwnd_pid, is_pid_elevated, top_level_hwnd_at};
use rapp_svc_windows::proto::Request;

const SCAN_LCTRL: Scan = Scan::normal(0x1D);
const SCAN_LALT: Scan = Scan::normal(0x38);
const SCAN_LSHIFT: Scan = Scan::normal(0x2A);
const SCAN_V: Scan = Scan::normal(0x2F);
const BATCH_MAX: usize = 64;

/// `InputOps` backed by `SendInput` locally, or routed through `secure-helper` in system mode.
pub struct WinInputOps {
    helper: Option<Arc<HelperSlot>>,
    scroll: ScrollAcc,
    pending_high_surrogate: Option<u16>,
    held_ctrl: bool,
    held_alt: bool,
    held_shift: bool,
    local_fallback_count: usize,
    sas_blocked: bool,
}

impl Default for WinInputOps {
    fn default() -> Self {
        Self::new()
    }
}

impl WinInputOps {
    pub fn new() -> Self {
        Self::with_helper(None)
    }

    pub fn with_helper(helper: Option<Arc<HelperSlot>>) -> Self {
        Self {
            helper,
            scroll: ScrollAcc::new(),
            pending_high_surrogate: None,
            held_ctrl: false,
            held_alt: false,
            held_shift: false,
            local_fallback_count: 0,
            sas_blocked: false,
        }
    }

    /// Number of input operations delivered via the local `SendInput` path (for fallback tests).
    pub fn local_fallback_count(&self) -> usize {
        self.local_fallback_count
    }

    /// Sends a net-zero relative mouse nudge (`+1, 0` then `-1, 0`) to wake a sleeping monitor
    /// or exit a screensaver without displacing the cursor or clicking any UI element.
    pub fn wake_display() {
        let ev = [
            Self::mouse_input(1, 0, 0, MOUSEEVENTF_MOVE),
            Self::mouse_input(-1, 0, 0, MOUSEEVENTF_MOVE),
        ];
        Self::send_batch(&ev);
    }

    /// Sends `msg` via the system-mode helper, reconnecting at most once if disconnected.
    fn try_helper(&self, msg: &ToHelper) -> bool {
        let Some(ref slot) = self.helper else {
            return false;
        };
        if let Some(c) = slot.get() {
            if c.send(msg).is_ok() {
                return true;
            }
        }
        // Helper unavailable -> ask once more; if still unavailable, caller falls back locally.
        if let Some(c) = slot.get_or_connect() {
            if c.send(msg).is_ok() {
                return true;
            }
        }
        false
    }

    fn mouse_kind_u8(kind: MouseKind) -> u8 {
        match kind {
            MouseKind::Move => 0,
            MouseKind::Down => 1,
            MouseKind::Up => 2,
            MouseKind::Drag => 3,
        }
    }

    fn mouse_button_u8(button: MouseButton) -> u8 {
        match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
        }
    }

    fn send_batch(inputs: &[INPUT]) -> u32 {
        if inputs.is_empty() {
            return 0;
        }
        unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) }
    }

    fn mouse_input(dx: i32, dy: i32, data: u32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn scan_input(scan: Scan, down: bool) -> INPUT {
        let mut flags = KEYEVENTF_SCANCODE;
        if scan.extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: scan.code,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn vk_input(vk: VIRTUAL_KEY, down: bool) -> INPUT {
        let flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn unicode_input(unit: u16, down: bool) -> INPUT {
        let flags = if down { KEYEVENTF_UNICODE } else { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn normalized_coords(at: Point) -> (i32, i32) {
        let monitors = enumerate_monitors();
        let (px, py) = point_to_physical(at, &monitors);
        let (vx, vy, vw, vh) = virtual_screen_pixels();
        let denom_x = (vw - 1).max(1) as f64;
        let denom_y = (vh - 1).max(1) as f64;
        let nx = (((px - vx) as f64 * 65535.0) / denom_x).round().clamp(0.0, 65535.0) as i32;
        let ny = (((py - vy) as f64 * 65535.0) / denom_y).round().clamp(0.0, 65535.0) as i32;
        (nx, ny)
    }

    fn is_modifier_key_code(mac_key_code: u16) -> bool {
        matches!(mac_key_code, 0x36..=0x38 | 0x3A..=0x3E)
    }

    fn sync_modifiers(&mut self, modifiers: u64, batch: &mut Vec<INPUT>) {
        let want = mods_for(modifiers);
        if want.ctrl != self.held_ctrl {
            batch.push(Self::scan_input(SCAN_LCTRL, want.ctrl));
            self.held_ctrl = want.ctrl;
        }
        if want.alt != self.held_alt {
            batch.push(Self::scan_input(SCAN_LALT, want.alt));
            self.held_alt = want.alt;
        }
        if want.shift != self.held_shift {
            batch.push(Self::scan_input(SCAN_LSHIFT, want.shift));
            self.held_shift = want.shift;
        }
    }
}

impl InputOps for WinInputOps {
    fn mouse(&mut self, kind: MouseKind, button: MouseButton, at: Point, click_count: u8) {
        if self.helper.is_some()
            && self.try_helper(&ToHelper::Mouse {
                kind: Self::mouse_kind_u8(kind),
                x: at.x,
                y: at.y,
                button: Self::mouse_button_u8(button),
                flags: 0,
                clicks: click_count,
            })
        {
            return;
        }
        self.local_fallback_count += 1;
        let (nx, ny) = Self::normalized_coords(at);
        let base = MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK | MOUSEEVENTF_MOVE;
        match kind {
            MouseKind::Move | MouseKind::Drag => {
                let ev = [Self::mouse_input(nx, ny, 0, base)];
                Self::send_batch(&ev);
            }
            MouseKind::Down => {
                let btn = match button {
                    MouseButton::Left => MOUSEEVENTF_LEFTDOWN,
                    MouseButton::Right => MOUSEEVENTF_RIGHTDOWN,
                };
                // A move precedes every button event (Plan D Task 7).
                let ev = [
                    Self::mouse_input(nx, ny, 0, base),
                    Self::mouse_input(nx, ny, 0, base | btn),
                ];
                Self::send_batch(&ev);
            }
            MouseKind::Up => {
                let btn = match button {
                    MouseButton::Left => MOUSEEVENTF_LEFTUP,
                    MouseButton::Right => MOUSEEVENTF_RIGHTUP,
                };
                let ev = [
                    Self::mouse_input(nx, ny, 0, base),
                    Self::mouse_input(nx, ny, 0, base | btn),
                ];
                Self::send_batch(&ev);
            }
        }
    }

    fn scroll(&mut self, at: Point, dx: f32, dy: f32) {
        if self.helper.is_some()
            && self.try_helper(&ToHelper::Scroll {
                x: at.x,
                y: at.y,
                dx: f64::from(dx),
                dy: f64::from(dy),
                flags: 0,
            })
        {
            return;
        }
        self.local_fallback_count += 1;
        let (hx, vy) = self.scroll.push(dx, dy);
        let mut batch = Vec::with_capacity(2);
        if vy != 0 {
            batch.push(Self::mouse_input(0, 0, vy as u32, MOUSEEVENTF_WHEEL));
        }
        if hx != 0 {
            // Protocol positive dx scrolls right (Windows HWHEEL positive = right).
            batch.push(Self::mouse_input(0, 0, hx as u32, MOUSEEVENTF_HWHEEL));
        }
        Self::send_batch(&batch);
    }

    fn key(&mut self, key_code: u16, modifiers: u64, down: bool) {
        if is_secure_attention(key_code, modifiers) {
            if down {
                if self.helper.is_some() || svc::resident() == Resident::System {
                    match svc::ask(&Request::Sas) {
                        Ok(resp) if resp.ok => {}
                        _ => {
                            self.sas_blocked = true;
                        }
                    }
                } else {
                    self.sas_blocked = true;
                }
            }
            return;
        }
        if self.helper.is_some()
            && self.try_helper(&ToHelper::Key { code: key_code, down, flags: modifiers })
        {
            return;
        }
        self.local_fallback_count += 1;
        let Some(scan) = scan_for(key_code) else {
            return;
        };
        let mut batch = Vec::with_capacity(6);
        if down && !Self::is_modifier_key_code(key_code) {
            self.sync_modifiers(modifiers, &mut batch);
        }
        batch.push(Self::scan_input(scan, down));
        match key_code {
            0x36 | 0x37 | 0x3B | 0x3E => self.held_ctrl = down,
            0x3A | 0x3D => self.held_alt = down,
            0x38 | 0x3C => self.held_shift = down,
            _ => {}
        }
        Self::send_batch(&batch);
    }

    fn text(&mut self, units: &[u16]) {
        if units.is_empty() {
            return;
        }
        if self.helper.is_some() {
            let mut copy = units.to_vec();
            let sent = self.try_helper(&ToHelper::Text { units: copy.clone() });
            copy.fill(0);
            if sent {
                return;
            }
        }
        self.local_fallback_count += 1;
        let mut combined = Vec::with_capacity(units.len() + 1);
        if let Some(hi) = self.pending_high_surrogate.take() {
            if units.first().is_some_and(|&u| (0xDC00..=0xDFFF).contains(&u)) {
                combined.push(hi);
            }
        }
        combined.extend_from_slice(units);
        // Hold back a trailing high surrogate so it is never sent alone to `SendInput` (Review Focus 3).
        if combined.last().is_some_and(|&u| (0xD800..=0xDBFF).contains(&u)) {
            self.pending_high_surrogate = combined.pop();
        }

        let mut batch = Vec::with_capacity(BATCH_MAX);
        let mut i = 0;
        while i < combined.len() {
            let u = combined[i];
            if u == 0x000D {
                // Drop '\r' (CRLF -> single Return on '\n').
                i += 1;
                continue;
            }
            if u == 0x000A {
                if batch.len() + 2 > BATCH_MAX {
                    Self::send_batch(&batch);
                    batch.clear();
                }
                batch.push(Self::vk_input(VK_RETURN, true));
                batch.push(Self::vk_input(VK_RETURN, false));
                i += 1;
                continue;
            }
            if u == 0x0009 {
                if batch.len() + 2 > BATCH_MAX {
                    Self::send_batch(&batch);
                    batch.clear();
                }
                batch.push(Self::vk_input(VK_TAB, true));
                batch.push(Self::vk_input(VK_TAB, false));
                i += 1;
                continue;
            }
            // Keep surrogate pairs together in the same `SendInput` call.
            if (0xD800..=0xDBFF).contains(&u) {
                if i + 1 < combined.len() && (0xDC00..=0xDFFF).contains(&combined[i + 1]) {
                    if batch.len() + 4 > BATCH_MAX {
                        Self::send_batch(&batch);
                        batch.clear();
                    }
                    let lo = combined[i + 1];
                    batch.push(Self::unicode_input(u, true));
                    batch.push(Self::unicode_input(u, false));
                    batch.push(Self::unicode_input(lo, true));
                    batch.push(Self::unicode_input(lo, false));
                    i += 2;
                    continue;
                }
                // Unpaired high surrogate: skip rather than injecting a lone surrogate.
                i += 1;
                continue;
            }
            if (0xDC00..=0xDFFF).contains(&u) {
                // Unpaired low surrogate: skip.
                i += 1;
                continue;
            }
            if batch.len() + 2 > BATCH_MAX {
                Self::send_batch(&batch);
                batch.clear();
            }
            batch.push(Self::unicode_input(u, true));
            batch.push(Self::unicode_input(u, false));
            i += 1;
        }
        Self::send_batch(&batch);
    }

    fn paste_key(&mut self) {
        if self.helper.is_some()
            && self.try_helper(&ToHelper::Key { code: 0x3B, down: true, flags: 0 })
            && self.try_helper(&ToHelper::Key { code: 0x09, down: true, flags: 0x0004_0000 })
            && self.try_helper(&ToHelper::Key { code: 0x09, down: false, flags: 0x0004_0000 })
            && self.try_helper(&ToHelper::Key { code: 0x3B, down: false, flags: 0 })
        {
            return;
        }
        self.local_fallback_count += 1;
        let ev = [
            Self::scan_input(SCAN_LCTRL, true),
            Self::scan_input(SCAN_V, true),
            Self::scan_input(SCAN_V, false),
            Self::scan_input(SCAN_LCTRL, false),
        ];
        Self::send_batch(&ev);
    }

    fn release(&mut self, keys: &[u16], buttons: &[MouseButton]) {
        self.pending_high_surrogate = None;
        if self.helper.is_some() {
            let btns: Vec<u8> = buttons.iter().copied().map(Self::mouse_button_u8).collect();
            if self.try_helper(&ToHelper::Release { keys: keys.to_vec(), buttons: btns }) {
                return;
            }
        }
        self.local_fallback_count += 1;
        let mut batch = Vec::new();
        for &code in keys {
            if let Some(scan) = scan_for(code) {
                batch.push(Self::scan_input(scan, false));
            }
        }
        if self.held_ctrl {
            batch.push(Self::scan_input(SCAN_LCTRL, false));
            self.held_ctrl = false;
        }
        if self.held_alt {
            batch.push(Self::scan_input(SCAN_LALT, false));
            self.held_alt = false;
        }
        if self.held_shift {
            batch.push(Self::scan_input(SCAN_LSHIFT, false));
            self.held_shift = false;
        }
        for &btn in buttons {
            let flag = match btn {
                MouseButton::Left => MOUSEEVENTF_LEFTUP,
                MouseButton::Right => MOUSEEVENTF_RIGHTUP,
            };
            batch.push(Self::mouse_input(0, 0, 0, flag));
        }
        Self::send_batch(&batch);
    }

    fn blocked_by(&mut self, at: Point) -> Option<String> {
        if std::mem::take(&mut self.sas_blocked) {
            return Some("sas".to_string());
        }
        if let Some(ref slot) = self.helper {
            if slot.is_connected() || slot.get_or_connect().is_some() {
                // With a live helper in system mode, elevated windows are operable.
                return None;
            }
        }
        let hwnd = top_level_hwnd_at(at)?;
        let pid = hwnd_pid(hwnd);
        if is_pid_elevated(pid) {
            return Some("elevated".to_string());
        }
        None
    }
}
