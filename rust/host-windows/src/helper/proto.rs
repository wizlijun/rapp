//! Wire protocol between `rapp-host` (worker) and `rapp-host secure-helper` (Plan F Task 4).
//!
//! Strictly portable: zero OS checks, zero `windows::`, zero `unsafe`.
//! Wire format: `[kind: u8][len: u32 LE][json payload (<= 64 KiB)]`.

use std::fmt;

use serde::{Deserialize, Serialize};

pub const HELPER_V: u32 = 1;
pub const MAX_PAYLOAD: usize = 64 * 1024;
pub const KIND_TO_HELPER: u8 = 1;
pub const KIND_FROM_HELPER: u8 = 2;

/// Commands sent from the worker to `secure-helper`.
#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToHelper {
    Hello { v: u32 },
    Capture { display: u32, on: bool },
    Ack { display: u32, seq: u64 },
    Mouse { kind: u8, x: f64, y: f64, button: u8, flags: u64, clicks: u8 },
    Scroll { x: f64, y: f64, dx: f64, dy: f64, flags: u64 },
    Key { code: u16, down: bool, flags: u64 },
    /// UTF-16 code units. `Debug` intentionally redacts all content to length only.
    Text { units: Vec<u16> },
    Release { keys: Vec<u16>, buttons: Vec<u8> },
    Wake,
    Window { hwnd: u64, op: WindowOp },
}

impl fmt::Debug for ToHelper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToHelper::Hello { v } => f.debug_struct("Hello").field("v", v).finish(),
            ToHelper::Capture { display, on } => {
                f.debug_struct("Capture").field("display", display).field("on", on).finish()
            }
            ToHelper::Ack { display, seq } => {
                f.debug_struct("Ack").field("display", display).field("seq", seq).finish()
            }
            ToHelper::Mouse { kind, x, y, button, flags, clicks } => f
                .debug_struct("Mouse")
                .field("kind", kind)
                .field("x", x)
                .field("y", y)
                .field("button", button)
                .field("flags", flags)
                .field("clicks", clicks)
                .finish(),
            ToHelper::Scroll { x, y, dx, dy, flags } => f
                .debug_struct("Scroll")
                .field("x", x)
                .field("y", y)
                .field("dx", dx)
                .field("dy", dy)
                .field("flags", flags)
                .finish(),
            ToHelper::Key { code, down, flags } => f
                .debug_struct("Key")
                .field("code", code)
                .field("down", down)
                .field("flags", flags)
                .finish(),
            ToHelper::Text { units } => write!(f, "Text {{ units: <{}> }}", units.len()),
            ToHelper::Release { keys, buttons } => f
                .debug_struct("Release")
                .field("keys", &keys.len())
                .field("buttons", &buttons.len())
                .finish(),
            ToHelper::Wake => write!(f, "Wake"),
            ToHelper::Window { hwnd, op } => {
                f.debug_struct("Window").field("hwnd", hwnd).field("op", op).finish()
            }
        }
    }
}

/// The only four window operations permitted on elevated windows (spec §7.4).
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(rename_all = "snake_case")]
pub enum WindowOp {
    Raise,
    Move { x: i32, y: i32 },
    Resize { w: i32, h: i32 },
    Close,
}

/// Notifications and surface announcements sent from `secure-helper` to the worker.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum FromHelper {
    Ready { v: u32, desktop: String },
    Desktop { name: String },
    Surface { display: u32, handle: u64, bytes: u64, width: u32, height: u32, stride: u32 },
    Frame { display: u32, seq: u64, dirty: Vec<[u32; 4]> },
    Gone { display: u32 },
    Error { text: String },
}

/// Encodes a framed message `[kind u8][len u32 LE][json payload]`.
pub fn encode<T: Serialize>(kind: u8, msg: &T) -> Vec<u8> {
    let payload = serde_json::to_vec(msg).expect("helper proto serialize");
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

/// Parses a 5-byte frame header, returning `Some((kind, payload_len))` if valid.
/// Returns `None` if fewer than 5 bytes, unknown `kind`, or `payload_len > MAX_PAYLOAD` (64 KiB).
pub fn decode_head(buf: &[u8]) -> Option<(u8, usize)> {
    if buf.len() < 5 {
        return None;
    }
    let kind = buf[0];
    if kind != KIND_TO_HELPER && kind != KIND_FROM_HELPER {
        return None;
    }
    let len = u32::from_le_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
    if len > MAX_PAYLOAD {
        return None;
    }
    Some((kind, len))
}

/// Decodes a `ToHelper` payload after `decode_head`.
pub fn decode_to_helper(kind: u8, payload: &[u8]) -> Result<ToHelper, &'static str> {
    if kind != KIND_TO_HELPER {
        return Err("unexpected message kind");
    }
    if payload.len() > MAX_PAYLOAD {
        return Err("payload too large");
    }
    serde_json::from_slice(payload).map_err(|_| "invalid json")
}

/// Decodes a `FromHelper` payload after `decode_head`.
pub fn decode_from_helper(kind: u8, payload: &[u8]) -> Result<FromHelper, &'static str> {
    if kind != KIND_FROM_HELPER {
        return Err("unexpected message kind");
    }
    if payload.len() > MAX_PAYLOAD {
        return Err("payload too large");
    }
    serde_json::from_slice(payload).map_err(|_| "invalid json")
}

/// Copies only the specified `[x, y, w, h]` dirty rectangles from `src` into `dst`.
/// Coordinates outside `(width, height)` are clamped safely.
pub fn copy_dirty_rects(
    dst: &mut [u8],
    dst_stride: usize,
    src: &[u8],
    src_stride: usize,
    width: usize,
    height: usize,
    dirty: &[[u32; 4]],
) {
    for &[rx, ry, rw, rh] in dirty {
        let x0 = (rx as usize).min(width);
        let y0 = (ry as usize).min(height);
        let x1 = x0.saturating_add(rw as usize).min(width);
        let y1 = y0.saturating_add(rh as usize).min(height);
        let copy_bytes = x1.saturating_sub(x0) * 4;
        if copy_bytes == 0 || y1 <= y0 {
            continue;
        }
        for y in y0..y1 {
            let s_off = y * src_stride + x0 * 4;
            let d_off = y * dst_stride + x0 * 4;
            if s_off + copy_bytes <= src.len() && d_off + copy_bytes <= dst.len() {
                dst[d_off..d_off + copy_bytes].copy_from_slice(&src[s_off..s_off + copy_bytes]);
            }
        }
    }
}
