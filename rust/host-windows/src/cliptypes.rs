//! Clipboard format <-> UTI mapping, Windows "HTML Format" framing, and DIB -> BGRA decoding (spec §6.7).

/// Supported Windows clipboard format families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    UnicodeText,
    Png,
    Dib,
    FileList,
    Html,
    Rtf,
}

/// Maps a protocol UTI string onto a Windows clipboard format (spec §6.7).
///
/// `public.tiff` maps to `Format::Png` (converted to PNG first). Unknown UTIs return `None`.
pub fn format_for_uti(uti: &str) -> Option<Format> {
    match uti {
        "public.utf8-plain-text" => Some(Format::UnicodeText),
        "public.png" | "public.tiff" => Some(Format::Png),
        "public.file-url" => Some(Format::FileList),
        "public.html" => Some(Format::Html),
        "public.rtf" => Some(Format::Rtf),
        _ => None,
    }
}

/// Maps a Windows clipboard format onto its canonical protocol UTI string.
pub fn uti_for_format(f: Format) -> &'static str {
    match f {
        Format::UnicodeText => "public.utf8-plain-text",
        Format::Png | Format::Dib => "public.png",
        Format::FileList => "public.file-url",
        Format::Html => "public.html",
        Format::Rtf => "public.rtf",
    }
}

/// Wraps an HTML fragment in the Windows `HTML Format` clipboard header with exact UTF-8 byte offsets.
pub fn html_wrap(fragment: &str) -> Vec<u8> {
    const PREFIX: &str = "<html><body>\r\n<!--StartFragment-->";
    const SUFFIX: &str = "<!--EndFragment-->\r\n</body></html>";
    // Header template has fixed byte length when offsets are 10-digit zero-padded decimals:
    // "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n"
    let header_len = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        0, 0, 0, 0
    )
    .len();
    let start_html = header_len;
    let start_fragment = start_html + PREFIX.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + SUFFIX.len();

    let mut out = String::with_capacity(end_html);
    out.push_str(&format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    ));
    out.push_str(PREFIX);
    out.push_str(fragment);
    out.push_str(SUFFIX);
    out.into_bytes()
}

/// Extracts the UTF-8 HTML fragment between `StartFragment` and `EndFragment` from Windows `HTML Format` bytes.
pub fn html_unwrap(bytes: &[u8]) -> Option<String> {
    let mut start_frag: Option<usize> = None;
    let mut end_frag: Option<usize> = None;

    // Scan ASCII header lines (at most first 1024 bytes).
    let header_slice = &bytes[..bytes.len().min(1024)];
    for line in header_slice.split(|&b| b == b'\n') {
        let trimmed = line.strip_suffix(b"\r").unwrap_or(line);
        let Ok(text) = std::str::from_utf8(trimmed) else {
            break;
        };
        if let Some((k, v)) = text.split_once(':') {
            if k.eq_ignore_ascii_case("StartFragment") {
                start_frag = v.trim().parse::<usize>().ok();
            } else if k.eq_ignore_ascii_case("EndFragment") {
                end_frag = v.trim().parse::<usize>().ok();
            }
        }
        if start_frag.is_some() && end_frag.is_some() {
            break;
        }
    }

    if let (Some(s), Some(e)) = (start_frag, end_frag) {
        if s <= e && e <= bytes.len() {
            return String::from_utf8(bytes[s..e].to_vec()).ok();
        }
    }

    // Fallback to HTML comment markers if header offsets were missing or invalid.
    let text = std::str::from_utf8(bytes).ok()?;
    let start_marker = "<!--StartFragment-->";
    let end_marker = "<!--EndFragment-->";
    let s = text.find(start_marker)? + start_marker.len();
    let e = text[s..].find(end_marker)? + s;
    Some(text[s..e].to_string())
}

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const MAX_DIB_BYTES: usize = 256 * 1024 * 1024;

fn read_u16(b: &[u8], off: usize) -> Option<u16> {
    let arr: [u8; 2] = b.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(arr))
}

fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    let arr: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_i32(b: &[u8], off: usize) -> Option<i32> {
    let arr: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(arr))
}

fn extract_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    if max_val == 0 {
        return 0;
    }
    let val = (pixel & mask) >> shift;
    if max_val == 255 {
        val as u8
    } else {
        ((u64::from(val) * 255 + u64::from(max_val) / 2) / u64::from(max_val)) as u8
    }
}

/// Decodes a Windows `CF_DIB` or `CF_DIBV5` memory block into tightly packed top-down BGRA pixels.
///
/// Supports 24-bit and 32-bit bitmaps, bottom-up and top-down, `BI_RGB` and `BI_BITFIELDS`.
pub fn dib_to_bgra(dib: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let header_size = read_u32(dib, 0)? as usize;
    if header_size < 40 || header_size > dib.len() {
        return None;
    }
    let width_i = read_i32(dib, 4)?;
    let height_i = read_i32(dib, 8)?;
    if width_i <= 0 || height_i == 0 {
        return None;
    }
    let width = width_i as usize;
    let top_down = height_i < 0;
    let height = height_i.unsigned_abs() as usize;

    let planes = read_u16(dib, 12)?;
    let bpp = read_u16(dib, 14)?;
    if planes != 1 || (bpp != 24 && bpp != 32) {
        return None;
    }

    let compression = read_u32(dib, 16)?;
    if compression != BI_RGB && compression != BI_BITFIELDS {
        return None;
    }
    if compression == BI_BITFIELDS && bpp != 32 {
        return None;
    }

    let clr_used = read_u32(dib, 32)? as usize;
    let (extra_masks, r_mask, g_mask, b_mask, a_mask) = if compression == BI_BITFIELDS {
        if header_size == 40 {
            let r = read_u32(dib, 40)?;
            let g = read_u32(dib, 44)?;
            let b = read_u32(dib, 48)?;
            (12usize, r, g, b, 0u32)
        } else if header_size >= 56 {
            let r = read_u32(dib, 40)?;
            let g = read_u32(dib, 44)?;
            let b = read_u32(dib, 48)?;
            let a = read_u32(dib, 52)?;
            (0usize, r, g, b, a)
        } else {
            return None;
        }
    } else if header_size >= 56 && bpp == 32 {
        (0usize, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, read_u32(dib, 52)?)
    } else {
        (0usize, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000)
    };

    let out_len = width.checked_mul(height)?.checked_mul(4)?;
    if out_len > MAX_DIB_BYTES {
        return None;
    }

    let row_stride = width.checked_mul(usize::from(bpp))?.checked_add(31)? / 32 * 4;
    let pixel_offset = header_size
        .checked_add(extra_masks)?
        .checked_add(clr_used.checked_mul(4)?)?;
    let total_src = pixel_offset.checked_add(row_stride.checked_mul(height)?)?;
    if dib.len() < total_src {
        return None;
    }

    let mut out = vec![0u8; out_len];
    let mut any_alpha_nonzero = false;

    for y in 0..height {
        let src_y = if top_down { y } else { height - 1 - y };
        let src_row = &dib[pixel_offset + src_y * row_stride..pixel_offset + (src_y + 1) * row_stride];
        let dst_row = &mut out[y * width * 4..(y + 1) * width * 4];

        if bpp == 24 {
            for x in 0..width {
                let s = x * 3;
                let d = x * 4;
                dst_row[d] = src_row[s];
                dst_row[d + 1] = src_row[s + 1];
                dst_row[d + 2] = src_row[s + 2];
                dst_row[d + 3] = 255;
            }
            any_alpha_nonzero = true;
        } else if compression == BI_RGB {
            for x in 0..width {
                let s = x * 4;
                let d = x * 4;
                dst_row[d] = src_row[s];
                dst_row[d + 1] = src_row[s + 1];
                dst_row[d + 2] = src_row[s + 2];
                let a = src_row[s + 3];
                if a != 0 {
                    any_alpha_nonzero = true;
                }
                dst_row[d + 3] = a;
            }
        } else {
            for x in 0..width {
                let s = x * 4;
                let px = u32::from_le_bytes([src_row[s], src_row[s + 1], src_row[s + 2], src_row[s + 3]]);
                let d = x * 4;
                dst_row[d] = extract_channel(px, b_mask);
                dst_row[d + 1] = extract_channel(px, g_mask);
                dst_row[d + 2] = extract_channel(px, r_mask);
                let a = if a_mask != 0 { extract_channel(px, a_mask) } else { 255 };
                if a != 0 {
                    any_alpha_nonzero = true;
                }
                dst_row[d + 3] = a;
            }
        }
    }

    // Many Windows apps write 32-bit BI_RGB DIBs with alpha bytes left at 0 (opaque RGBX).
    if !any_alpha_nonzero {
        for px in out.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }

    Some((width, height, out))
}
