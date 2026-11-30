//! Stable window and display identifier mappings (spec §6.3).

const FNV1A_32_OFFSET: u32 = 0x811c_9dc5;
const FNV1A_32_PRIME: u32 = 0x0100_0193;

/// Maps an `HWND` value to a protocol `u32` window id (low 32 bits).
///
/// For any non-zero `HWND`, 0 is never returned.
pub fn window_id(hwnd: usize) -> u32 {
    if hwnd == 0 {
        return 0;
    }
    let low = (hwnd & 0xFFFF_FFFF) as u32;
    if low != 0 {
        low
    } else {
        ((hwnd >> 32) as u32).max(1)
    }
}

/// Computes a stable non-zero display id from a monitor device interface path (or `\\.\DISPLAYn` fallback).
///
/// Uses FNV-1a 32-bit over the lower-cased UTF-8 bytes; a hash of `0` is mapped to `1`.
pub fn display_id(device_path: &str) -> u32 {
    let lower = device_path.to_lowercase();
    let mut hash = FNV1A_32_OFFSET;
    for b in lower.as_bytes() {
        hash ^= u32::from(*b);
        hash = hash.wrapping_mul(FNV1A_32_PRIME);
    }
    nonzero_id(hash)
}

fn nonzero_id(hash: u32) -> u32 {
    if hash == 0 {
        1
    } else {
        hash
    }
}

#[cfg(test)]
mod tests {
    use super::nonzero_id;

    #[test]
    fn zero_hash_becomes_one() {
        assert_eq!(nonzero_id(0), 1);
        assert_eq!(nonzero_id(1), 1);
        assert_eq!(nonzero_id(0x1234_5678), 0x1234_5678);
    }
}
