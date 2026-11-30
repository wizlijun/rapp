//! Win32 clipboard with 5x20 ms open retry, privacy markers, PNG/DIB/HDROP/HTML/RTF, and snapshot/restore (Task 8, Probe H5).
//!
//! Privacy: never logs clipboard contents.

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use rapp_host_core::clipboard::ClipSource;
use rapp_host_core::platform::{ClipRead, ClipSnapshot, ClipboardOps};
use rapp_host_core::transfers::{FileRef, ReceivedItem};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};

use crate::cliptypes::{dib_to_bgra, format_for_uti, html_unwrap, html_wrap, Format};

const OPEN_RETRIES: usize = 5;
const OPEN_RETRY_DELAY: Duration = Duration::from_millis(20);
const MAX_SNAPSHOT_BYTES: usize = 64 << 20;

struct RegisteredFormats {
    png: u32,
    html: u32,
    rtf: u32,
    exclude_monitor: u32,
    can_history: u32,
    can_cloud: u32,
}

fn reg_format(name: &str) -> u32 {
    let w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { RegisterClipboardFormatW(PCWSTR(w.as_ptr())) }
}

fn formats() -> &'static RegisteredFormats {
    static FMTS: OnceLock<RegisteredFormats> = OnceLock::new();
    FMTS.get_or_init(|| RegisteredFormats {
        png: reg_format("PNG"),
        html: reg_format("HTML Format"),
        rtf: reg_format("Rich Text Format"),
        exclude_monitor: reg_format("ExcludeClipboardContentFromMonitorProcessing"),
        can_history: reg_format("CanIncludeInClipboardHistory"),
        can_cloud: reg_format("CanUploadToCloudClipboard"),
    })
}

struct ClipboardGuard;

impl ClipboardGuard {
    fn open() -> Result<Self, String> {
        for attempt in 0..OPEN_RETRIES {
            if unsafe { OpenClipboard(Some(HWND::default())).is_ok() } {
                return Ok(Self);
            }
            if attempt + 1 < OPEN_RETRIES {
                std::thread::sleep(OPEN_RETRY_DELAY);
            }
        }
        Err("clipboard busy".to_string())
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn read_global_bytes(fmt: u32) -> Option<Vec<u8>> {
    let handle = unsafe { GetClipboardData(fmt) }.ok()?;
    if handle.0.is_null() {
        return None;
    }
    let hglobal = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(hglobal) };
    if size == 0 {
        return None;
    }
    let ptr = unsafe { GlobalLock(hglobal) };
    if ptr.is_null() {
        return None;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr as *const u8, size) };
    let data = slice.to_vec();
    let _ = unsafe { GlobalUnlock(hglobal) };
    Some(data)
}

fn set_global_bytes(fmt: u32, bytes: &[u8]) -> Result<(), String> {
    let hglobal = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }
        .map_err(|e| format!("GlobalAlloc: {e}"))?;
    let ptr = unsafe { GlobalLock(hglobal) };
    if ptr.is_null() {
        let _ = unsafe { GlobalFree(Some(hglobal)) };
        return Err("GlobalLock failed".to_string());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        let _ = GlobalUnlock(hglobal);
    }
    if unsafe { SetClipboardData(fmt, Some(HANDLE(hglobal.0))).is_err() } {
        let _ = unsafe { GlobalFree(Some(hglobal)) };
        return Err(format!("SetClipboardData({fmt}) failed"));
    }
    Ok(())
}

fn format_available(fmt: u32) -> bool {
    fmt != 0 && unsafe { IsClipboardFormatAvailable(fmt).is_ok() }
}

fn dword_marker_is_zero(fmt: u32) -> bool {
    if !format_available(fmt) {
        return false;
    }
    let Some(bytes) = read_global_bytes(fmt) else {
        return false;
    };
    bytes.len() >= 4 && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0
}

fn is_concealed() -> bool {
    let f = formats();
    format_available(f.exclude_monitor)
        || dword_marker_is_zero(f.can_history)
        || dword_marker_is_zero(f.can_cloud)
}

fn read_unicode_text() -> Option<String> {
    let bytes = read_global_bytes(CF_UNICODETEXT.0 as u32)?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

fn read_hdrop_files() -> Option<Vec<FileRef>> {
    let handle = unsafe { GetClipboardData(CF_HDROP.0 as u32) }.ok()?;
    if handle.0.is_null() {
        return None;
    }
    let hdrop = HDROP(handle.0);
    let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) };
    if count == 0 {
        return None;
    }
    let mut files = Vec::with_capacity(count as usize);
    for i in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, i, None) };
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let got = unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) };
        if got == 0 {
            continue;
        }
        let path = PathBuf::from(String::from_utf16_lossy(&buf[..got as usize]));
        let (size, modified) = match std::fs::metadata(&path) {
            Ok(m) => (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)),
            Err(_) => (0, SystemTime::UNIX_EPOCH),
        };
        files.push(FileRef { path, size, modified });
    }
    if files.is_empty() { None } else { Some(files) }
}

fn bgra_to_png(width: usize, height: usize, bgra: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || bgra.len() < width * height * 4 {
        return None;
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (src, dst) in bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(Cursor::new(&mut out), width as u32, height as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
    }
    Some(out)
}

fn png_to_dibv5(png_bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let w = info.width as usize;
    let h = info.height as usize;
    let src = &buf[..info.buffer_size()];

    // BITMAPV5HEADER (124 bytes) + bottom-up 32-bit BGRA pixels.
    let header_size = 124usize;
    let pixel_bytes = w.checked_mul(h)?.checked_mul(4)?;
    let mut dib = vec![0u8; header_size + pixel_bytes];
    dib[0..4].copy_from_slice(&(header_size as u32).to_le_bytes());
    dib[4..8].copy_from_slice(&(w as i32).to_le_bytes());
    dib[8..12].copy_from_slice(&(h as i32).to_le_bytes()); // bottom-up
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&32u16.to_le_bytes());
    dib[16..20].copy_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
    dib[20..24].copy_from_slice(&(pixel_bytes as u32).to_le_bytes());
    // RGBA bitmasks (BGRA in little-endian u32)
    dib[40..44].copy_from_slice(&0x00FF_0000u32.to_le_bytes()); // R
    dib[44..48].copy_from_slice(&0x0000_FF00u32.to_le_bytes()); // G
    dib[48..52].copy_from_slice(&0x0000_00FFu32.to_le_bytes()); // B
    dib[52..56].copy_from_slice(&0xFF00_0000u32.to_le_bytes()); // A
    dib[56..60].copy_from_slice(&0x7352_4742u32.to_le_bytes()); // LCS_sRGB ("sRGB")

    let dst_pixels = &mut dib[header_size..];
    for y in 0..h {
        let dst_y = h - 1 - y;
        let dst_row = &mut dst_pixels[dst_y * w * 4..(dst_y + 1) * w * 4];
        match info.color_type {
            png::ColorType::Rgba => {
                let row = &src[y * w * 4..(y + 1) * w * 4];
                for x in 0..w {
                    dst_row[x * 4] = row[x * 4 + 2];
                    dst_row[x * 4 + 1] = row[x * 4 + 1];
                    dst_row[x * 4 + 2] = row[x * 4];
                    dst_row[x * 4 + 3] = row[x * 4 + 3];
                }
            }
            png::ColorType::Rgb => {
                let row = &src[y * w * 3..(y + 1) * w * 3];
                for x in 0..w {
                    dst_row[x * 4] = row[x * 3 + 2];
                    dst_row[x * 4 + 1] = row[x * 3 + 1];
                    dst_row[x * 4 + 2] = row[x * 3];
                    dst_row[x * 4 + 3] = 255;
                }
            }
            png::ColorType::GrayscaleAlpha => {
                let row = &src[y * w * 2..(y + 1) * w * 2];
                for x in 0..w {
                    let g = row[x * 2];
                    dst_row[x * 4] = g;
                    dst_row[x * 4 + 1] = g;
                    dst_row[x * 4 + 2] = g;
                    dst_row[x * 4 + 3] = row[x * 2 + 1];
                }
            }
            png::ColorType::Grayscale => {
                let row = &src[y * w..(y + 1) * w];
                for x in 0..w {
                    let g = row[x];
                    dst_row[x * 4] = g;
                    dst_row[x * 4 + 1] = g;
                    dst_row[x * 4 + 2] = g;
                    dst_row[x * 4 + 3] = 255;
                }
            }
            _ => return None,
        }
    }
    Some(dib)
}

fn build_hdrop(path: &std::path::Path) -> Vec<u8> {
    let header_size = std::mem::size_of::<DROPFILES>();
    let path_str = path.to_string_lossy();
    let mut wide: Vec<u16> = path_str.encode_utf16().collect();
    wide.push(0); // NUL for file path
    wide.push(0); // Double-NUL terminator
    let mut out = vec![0u8; header_size + wide.len() * 2];
    let df = DROPFILES {
        pFiles: header_size as u32,
        pt: Default::default(),
        fNC: windows::core::BOOL(0),
        fWide: windows::core::BOOL(1),
    };
    unsafe {
        std::ptr::copy_nonoverlapping(
            (&df as *const DROPFILES).cast::<u8>(),
            out.as_mut_ptr(),
            header_size,
        );
    }
    for (i, u) in wide.iter().enumerate() {
        out[header_size + i * 2..header_size + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
    }
    out
}

/// Skip non-HGLOBAL handle-typed clipboard formats (GDI bitmaps, metafiles, palettes).
fn is_handle_typed_format(fmt: u32) -> bool {
    matches!(fmt, 2 | 3 | 9 | 14 | 0x0082 | 0x0083 | 0x008E)
}

struct SavedClipboard {
    entries: Vec<(u32, Vec<u8>)>,
}

pub struct WinClipboardOps;

impl WinClipboardOps {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WinClipboardOps {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardOps for WinClipboardOps {
    fn change_count(&mut self) -> i64 {
        i64::from(unsafe { GetClipboardSequenceNumber() })
    }

    fn read(&mut self) -> Option<ClipRead> {
        let _guard = ClipboardGuard::open().ok()?;
        if is_concealed() {
            return Some(ClipRead {
                source: ClipSource::None,
                text: None,
                image_png: None,
                files: Vec::new(),
                data: None,
                concealed: true,
            });
        }

        let f = formats();
        // Priority matches `host_core::clipboard::clip_kind`: Files -> Image -> Text -> Data (HTML / RTF).
        if format_available(CF_HDROP.0 as u32) {
            if let Some(files) = read_hdrop_files() {
                return Some(ClipRead {
                    source: ClipSource::Files,
                    text: None,
                    image_png: None,
                    files,
                    data: None,
                    concealed: false,
                });
            }
        }

        if format_available(f.png) {
            if let Some(png) = read_global_bytes(f.png) {
                return Some(ClipRead {
                    source: ClipSource::Image,
                    text: None,
                    image_png: Some(png),
                    files: Vec::new(),
                    data: None,
                    concealed: false,
                });
            }
        }

        if format_available(CF_DIBV5.0 as u32) || format_available(CF_DIB.0 as u32) {
            let dib = read_global_bytes(CF_DIBV5.0 as u32)
                .or_else(|| read_global_bytes(CF_DIB.0 as u32));
            if let Some(dib_bytes) = dib {
                if let Some((w, h, bgra)) = dib_to_bgra(&dib_bytes) {
                    if let Some(png) = bgra_to_png(w, h, &bgra) {
                        return Some(ClipRead {
                            source: ClipSource::Image,
                            text: None,
                            image_png: Some(png),
                            files: Vec::new(),
                            data: None,
                            concealed: false,
                        });
                    }
                }
            }
        }

        if format_available(CF_UNICODETEXT.0 as u32) {
            if let Some(text) = read_unicode_text() {
                return Some(ClipRead {
                    source: ClipSource::Text,
                    text: Some(text),
                    image_png: None,
                    files: Vec::new(),
                    data: None,
                    concealed: false,
                });
            }
        }

        if format_available(f.html) {
            if let Some(raw) = read_global_bytes(f.html) {
                if let Some(frag) = html_unwrap(&raw) {
                    return Some(ClipRead {
                        source: ClipSource::Data { uti: "public.html".to_string() },
                        text: None,
                        image_png: None,
                        files: Vec::new(),
                        data: Some(frag.into_bytes()),
                        concealed: false,
                    });
                }
            }
        }

        if format_available(f.rtf) {
            if let Some(raw) = read_global_bytes(f.rtf) {
                return Some(ClipRead {
                    source: ClipSource::Data { uti: "public.rtf".to_string() },
                    text: None,
                    image_png: None,
                    files: Vec::new(),
                    data: Some(raw),
                    concealed: false,
                });
            }
        }

        None
    }

    fn write(&mut self, item: &ReceivedItem) -> Result<i64, String> {
        let _guard = ClipboardGuard::open()?;
        unsafe { EmptyClipboard() }.map_err(|e| format!("EmptyClipboard: {e}"))?;
        let f = formats();

        match item {
            ReceivedItem::Text(text) => {
                let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
                for u in text.encode_utf16() {
                    bytes.extend_from_slice(&u.to_le_bytes());
                }
                bytes.extend_from_slice(&[0, 0]);
                set_global_bytes(CF_UNICODETEXT.0 as u32, &bytes)?;
            }
            ReceivedItem::Image(png_bytes) => {
                if f.png != 0 {
                    set_global_bytes(f.png, png_bytes)?;
                }
                if let Some(dib) = png_to_dibv5(png_bytes) {
                    let _ = set_global_bytes(CF_DIBV5.0 as u32, &dib);
                }
            }
            ReceivedItem::File(path) => {
                let hdrop = build_hdrop(path);
                set_global_bytes(CF_HDROP.0 as u32, &hdrop)?;
            }
            ReceivedItem::Data { uti, bytes } => match format_for_uti(uti) {
                Some(Format::Html) if f.html != 0 => {
                    let text = String::from_utf8_lossy(bytes);
                    let wrapped = html_wrap(&text);
                    set_global_bytes(f.html, &wrapped)?;
                }
                Some(Format::Rtf) if f.rtf != 0 => {
                    set_global_bytes(f.rtf, bytes)?;
                }
                Some(Format::UnicodeText) => {
                    let text = String::from_utf8_lossy(bytes);
                    let mut wide = Vec::with_capacity((text.len() + 1) * 2);
                    for u in text.encode_utf16() {
                        wide.extend_from_slice(&u.to_le_bytes());
                    }
                    wide.extend_from_slice(&[0, 0]);
                    set_global_bytes(CF_UNICODETEXT.0 as u32, &wide)?;
                }
                Some(Format::Png) => {
                    if f.png != 0 {
                        set_global_bytes(f.png, bytes)?;
                    }
                    if let Some(dib) = png_to_dibv5(bytes) {
                        let _ = set_global_bytes(CF_DIBV5.0 as u32, &dib);
                    }
                }
                _ => return Err("not supported".to_string()),
            },
        }

        drop(_guard);
        Ok(i64::from(unsafe { GetClipboardSequenceNumber() }))
    }

    fn snapshot(&mut self) -> Option<ClipSnapshot> {
        let _guard = ClipboardGuard::open().ok()?;
        let mut entries = Vec::new();
        let mut total = 0usize;
        let mut fmt = 0u32;
        loop {
            fmt = unsafe { EnumClipboardFormats(fmt) };
            if fmt == 0 {
                break;
            }
            if is_handle_typed_format(fmt) {
                continue;
            }
            if let Some(bytes) = read_global_bytes(fmt) {
                total = total.saturating_add(bytes.len());
                if total > MAX_SNAPSHOT_BYTES {
                    return None;
                }
                entries.push((fmt, bytes));
            }
        }
        Some(ClipSnapshot(Box::new(SavedClipboard { entries })))
    }

    fn restore(&mut self, s: ClipSnapshot) -> Option<i64> {
        let saved = s.0.downcast::<SavedClipboard>().ok()?;
        let _guard = ClipboardGuard::open().ok()?;
        unsafe { EmptyClipboard() }.ok()?;
        for (fmt, bytes) in &saved.entries {
            let _ = set_global_bytes(*fmt, bytes);
        }
        drop(_guard);
        Some(i64::from(unsafe { GetClipboardSequenceNumber() }))
    }
}
