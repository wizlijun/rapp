//! Back-to-front BGRA compositing onto an opaque canvas (spec §6.5).

/// One layer to composite onto a BGRA canvas. Coordinates and sizes are in pixels.
pub struct Layer<'a> {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub height: usize,
    pub bgra: &'a [u8],
    pub stride: usize,
    pub opaque: bool,
}

/// Paints `layers` back to front onto a canvas of `width × height` cleared to opaque black.
///
/// Layers may lie partly or wholly outside. `opaque` layers copy directly (with alpha forced to
/// 255); non-opaque layers blend "source over" assuming premultiplied alpha. The output is
/// tightly packed (`width * 4` bytes per row) and always opaque.
pub fn compose(width: usize, height: usize, layers: &[Layer]) -> Vec<u8> {
    let total_pixels = width.saturating_mul(height);
    let mut canvas = vec![0u8; total_pixels.saturating_mul(4)];
    for px in canvas.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    if width == 0 || height == 0 {
        return canvas;
    }
    let cw = width as i64;
    let ch = height as i64;
    for layer in layers {
        if layer.width == 0 || layer.height == 0 || layer.stride < layer.width.saturating_mul(4) {
            continue;
        }
        let needed = (layer.height - 1)
            .saturating_mul(layer.stride)
            .saturating_add(layer.width.saturating_mul(4));
        if layer.bgra.len() < needed {
            continue;
        }
        let lx0 = i64::from(layer.x);
        let ly0 = i64::from(layer.y);
        let lx1 = lx0.saturating_add(layer.width as i64);
        let ly1 = ly0.saturating_add(layer.height as i64);

        let x0 = lx0.max(0).min(cw);
        let y0 = ly0.max(0).min(ch);
        let x1 = lx1.max(0).min(cw);
        let y1 = ly1.max(0).min(ch);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let copy_w = (x1 - x0) as usize;
        let src_x_off = (x0 - lx0) as usize;
        let dst_x_off = x0 as usize;

        for cy in y0..y1 {
            let sy = (cy - ly0) as usize;
            let src_row = &layer.bgra[sy * layer.stride + src_x_off * 4..sy * layer.stride + (src_x_off + copy_w) * 4];
            let dst_start = ((cy as usize) * width + dst_x_off) * 4;
            let dst_row = &mut canvas[dst_start..dst_start + copy_w * 4];
            if layer.opaque {
                dst_row.copy_from_slice(src_row);
                for px in dst_row.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
            } else {
                for (s, d) in src_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<4>().0.iter_mut()) {
                    let sa = u32::from(s[3]);
                    if sa == 255 {
                        d[0] = s[0];
                        d[1] = s[1];
                        d[2] = s[2];
                        d[3] = 255;
                    } else if sa > 0 {
                        let inv = 255 - sa;
                        d[0] = (u32::from(s[0]) + (u32::from(d[0]) * inv + 127) / 255).min(255) as u8;
                        d[1] = (u32::from(s[1]) + (u32::from(d[1]) * inv + 127) / 255).min(255) as u8;
                        d[2] = (u32::from(s[2]) + (u32::from(d[2]) * inv + 127) / 255).min(255) as u8;
                        d[3] = 255;
                    }
                }
            }
        }
    }
    canvas
}
