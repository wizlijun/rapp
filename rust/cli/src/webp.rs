//! Pictures on their way to the center service become WebP here (round-table data spec 2026-12-31 §4): the original stays
//! where it is. Told by their bytes, never by the file's name.

use ::webp::{Encoder, PixelLayout, WebPConfig};

/// A PNG as WebP: quality 85 with the alpha channel kept whole, or `lossless` (masks). A WebP comes back as it is.
pub fn to_webp(bytes: &[u8], lossless: bool) -> Result<Vec<u8>, String> {
    match rapp_patrol::pic::size(bytes) {
        Some(_) if bytes.starts_with(b"RIFF") => return Ok(bytes.to_vec()),
        Some(s) if s.w <= 8192 && s.h <= 8192 => {}
        Some(s) => return Err(format!("太大了：{}×{}，每边最多 8192", s.w, s.h)),
        None => return Err("只收 PNG 和 WebP".into()),
    }
    let (rgba, w, h) = pixels(bytes).map_err(|e| format!("打不开：{e}"))?;
    let mut c = WebPConfig::new().map_err(|()| "转不了 WebP".to_string())?;
    (c.quality, c.alpha_quality) = (85.0, 100);
    if lossless {
        // `exact`: what is under full transparency is kept too.
        (c.lossless, c.exact, c.quality) = (1, 1, 75.0);
    }
    let out = Encoder::new(&rgba, PixelLayout::Rgba, w, h).encode_advanced(&c).map_err(|e| format!("转不了 WebP：{e:?}"))?;
    Ok(out.to_vec())
}

/// The picture of a PNG as 8-bit RGBA.
fn pixels(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let mut d = png::Decoder::new(bytes);
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size()];
    let f = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let px = &buf[..f.buffer_size()];
    let rgba = match f.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|p| [*p, *p, *p, 255]).collect(),
        png::ColorType::Indexed => return Err("调色板没展开".into()),
    };
    Ok((rgba, f.width, f.height))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `w`×`h` PNG: `rgba` in the middle, transparent on a border of a quarter of the width.
    pub(crate) fn png_of(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        let edge = w / 4;
        let px: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| if x < edge || y < edge || x >= w - edge { [0; 4] } else { rgba })).collect();
        e.write_header().unwrap().write_image_data(&px).unwrap();
        out
    }

    #[test]
    fn a_png_becomes_webp_with_its_size_and_clear_corners() {
        let png = png_of(120, 160, [200, 60, 30, 255]);
        for lossless in [false, true] {
            let w = to_webp(&png, lossless).unwrap();
            let s = rapp_patrol::pic::size(&w).unwrap();
            assert_eq!((&w[8..12], s.w, s.h, s.alpha), (&b"WEBP"[..], 120, 160, true));
            let d = ::webp::Decoder::new(&w).decode().unwrap();
            assert_eq!(d[3], 0, "the corner stays clear");
            let mid = ((80 * 120 + 60) * 4) as usize;
            assert_eq!(d[mid + 3], 255);
            assert!((i32::from(d[mid]) - 200).abs() < 12, "{}", d[mid]);
            if lossless {
                assert_eq!(d[mid..mid + 4], [200, 60, 30, 255]);
            }
            assert_eq!(to_webp(&w, false).unwrap(), w, "a WebP is left alone");
        }
        assert_eq!(to_webp(&png, false).unwrap(), to_webp(&png, false).unwrap(), "the same picture, the same bytes");
    }

    #[test]
    fn other_kinds_and_broken_ones_are_refused() {
        assert_eq!(to_webp(&[0xff, 0xd8, 0xff, 0xe0], false).unwrap_err(), "只收 PNG 和 WebP");
        assert_eq!(to_webp(b"", false).unwrap_err(), "只收 PNG 和 WebP");
        let png = png_of(40, 40, [1, 2, 3, 255]);
        assert!(to_webp(&png[..60], false).unwrap_err().starts_with("打不开"));
    }

    #[test]
    fn plain_kinds_of_png_are_read() {
        for (color, n) in [(png::ColorType::Rgb, 3), (png::ColorType::Grayscale, 1), (png::ColorType::GrayscaleAlpha, 2)] {
            let mut out = Vec::new();
            let mut e = png::Encoder::new(&mut out, 8, 8);
            e.set_color(color);
            e.write_header().unwrap().write_image_data(&vec![90; 64 * n]).unwrap();
            let w = to_webp(&out, true).unwrap();
            assert_eq!(rapp_patrol::pic::size(&w).map(|s| (s.w, s.h)), Some((8, 8)), "{color:?}");
        }
    }
}
