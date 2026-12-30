//! What a picture's own first bytes say: its size, and whether it has an alpha channel. PNG and WebP; the pixels are not
//! read here.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub w: u32,
    pub h: u32,
    pub alpha: bool,
}

fn le(b: &[u8]) -> u32 {
    b.iter().rev().fold(0, |n, x| n << 8 | u32::from(*x))
}

pub fn size(b: &[u8]) -> Option<Size> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        let (w, h, kind) = (b.get(16..20)?, b.get(20..24)?, *b.get(25)?);
        let be = |x: &[u8]| x.iter().fold(0, |n, x| n << 8 | u32::from(*x));
        return (&b[12..16] == b"IHDR").then(|| Size { w: be(w), h: be(h), alpha: kind == 4 || kind == 6 });
    }
    if b.len() < 30 || &b[..4] != b"RIFF" || &b[8..12] != b"WEBP" {
        return None;
    }
    match &b[12..16] {
        b"VP8X" => Some(Size { w: le(&b[24..27]) + 1, h: le(&b[27..30]) + 1, alpha: b[20] & 0x10 != 0 }),
        b"VP8L" if b[20] == 0x2f => {
            let v = le(&b[21..25]);
            Some(Size { w: (v & 0x3fff) + 1, h: (v >> 14 & 0x3fff) + 1, alpha: v >> 28 & 1 == 1 })
        }
        b"VP8 " if b[23..26] == [0x9d, 0x01, 0x2a] => Some(Size { w: le(&b[26..28]) & 0x3fff, h: le(&b[28..30]) & 0x3fff, alpha: false }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riff(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(body);
        b.resize(40, 0);
        b
    }

    #[test]
    fn sizes_of_each_kind() {
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&[0, 0, 6, 0, 0, 0, 8, 0, 8, 6, 0, 0, 0]);
        assert_eq!(size(&png), Some(Size { w: 1536, h: 2048, alpha: true }));
        assert_eq!(size(&png[..20]), None, "cut short");
        assert_eq!(size(&riff(b"VP8X", &[0x10, 0, 0, 0, 0xff, 5, 0, 0xff, 7, 0])), Some(Size { w: 1536, h: 2048, alpha: true }));
        let v: u32 = 1535 | 2047 << 14 | 1 << 28;
        let mut l = vec![0x2f];
        l.extend_from_slice(&v.to_le_bytes());
        assert_eq!(size(&riff(b"VP8L", &l)), Some(Size { w: 1536, h: 2048, alpha: true }));
        assert_eq!(size(&riff(b"VP8 ", &[0, 0, 0, 0x9d, 1, 0x2a, 0, 6, 0, 8])), Some(Size { w: 1536, h: 2048, alpha: false }));
        assert_eq!(size(b"GIF89a"), None);
        assert_eq!(size(&riff(b"ANIM", &[])), None);
    }
}
