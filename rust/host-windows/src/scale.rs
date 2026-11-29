//! Area-average BGRA downscaling (spec §6.5).

/// Area-average downscale of BGRA pixels (or exact tightly packed copy when sizes match).
///
/// Never upscales: returns `None` if `dst_w > src_w`, `dst_h > src_h`, any dimension is 0,
/// or `src` is shorter than `(src_h - 1) * src_stride + src_w * 4`.
pub fn downscale(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    src_stride: usize,
    dst_w: usize,
    dst_h: usize,
) -> Option<Vec<u8>> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 || dst_w > src_w || dst_h > src_h {
        return None;
    }
    let min_stride = src_w.checked_mul(4)?;
    if src_stride < min_stride {
        return None;
    }
    let needed = (src_h - 1).checked_mul(src_stride)?.checked_add(min_stride)?;
    if src.len() < needed {
        return None;
    }

    let out_len = dst_w.checked_mul(dst_h)?.checked_mul(4)?;
    let mut dst = vec![0u8; out_len];

    if dst_w == src_w && dst_h == src_h {
        for y in 0..dst_h {
            let s = y * src_stride;
            let d = y * dst_w * 4;
            dst[d..d + dst_w * 4].copy_from_slice(&src[s..s + dst_w * 4]);
        }
        return Some(dst);
    }

    // Exact rational box filter: work in units of (1 / dst_w) horizontally and (1 / dst_h) vertically.
    // Every dst pixel covers total horizontal weight `src_w` and vertical weight `src_h`.
    let total_w = (src_w as u64).checked_mul(src_h as u64)?;
    let half = total_w / 2;

    // Precompute horizontal spans (px_start, px_end, weights) for each dx.
    let mut x_spans: Vec<(usize, usize, Vec<u64>)> = Vec::with_capacity(dst_w);
    for dx in 0..dst_w {
        let sx0 = dx * src_w;
        let sx1 = (dx + 1) * src_w;
        let px0 = sx0 / dst_w;
        let px1 = sx1.div_ceil(dst_w).min(src_w);
        let mut weights = Vec::with_capacity(px1 - px0);
        for px in px0..px1 {
            let lo = sx0.max(px * dst_w);
            let hi = sx1.min((px + 1) * dst_w);
            weights.push((hi - lo) as u64);
        }
        x_spans.push((px0, px1, weights));
    }

    for dy in 0..dst_h {
        let sy0 = dy * src_h;
        let sy1 = (dy + 1) * src_h;
        let py0 = sy0 / dst_h;
        let py1 = sy1.div_ceil(dst_h).min(src_h);

        for (dx, (px0, px1, xw)) in x_spans.iter().enumerate() {
            let mut sum_b: u64 = 0;
            let mut sum_g: u64 = 0;
            let mut sum_r: u64 = 0;
            let mut sum_a: u64 = 0;

            for py in py0..py1 {
                let y_lo = sy0.max(py * dst_h);
                let y_hi = sy1.min((py + 1) * dst_h);
                let wy = (y_hi - y_lo) as u64;
                let row_off = py * src_stride;

                for (i, px) in (*px0..*px1).enumerate() {
                    let w = wy * xw[i];
                    let off = row_off + px * 4;
                    sum_b += u64::from(src[off]) * w;
                    sum_g += u64::from(src[off + 1]) * w;
                    sum_r += u64::from(src[off + 2]) * w;
                    sum_a += u64::from(src[off + 3]) * w;
                }
            }

            let dst_off = (dy * dst_w + dx) * 4;
            dst[dst_off] = ((sum_b + half) / total_w).min(255) as u8;
            dst[dst_off + 1] = ((sum_g + half) / total_w).min(255) as u8;
            dst[dst_off + 2] = ((sum_r + half) / total_w).min(255) as u8;
            dst[dst_off + 3] = ((sum_a + half) / total_w).min(255) as u8;
        }
    }

    Some(dst)
}
