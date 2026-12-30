//! The WAV of `rapp speak --out` (rapp-speak spec R3.5): the gateway streams a header whose two lengths are 0xFFFFFFFF
//! (tts spec R6.1), then 16-bit PCM; the file gets a 44-byte header with both lengths filled in.

/// What the samples are.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Fmt {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits: u16,
}

impl Fmt {
    fn block(self) -> usize {
        usize::from(self.channels) * usize::from(self.bits / 8)
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The format, where the samples start and the length the `data` chunk declares; None when `b` is not a PCM WAV.
pub fn header(b: &[u8]) -> Option<(Fmt, usize, u32)> {
    if b.get(0..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12usize;
    let mut fmt = None;
    loop {
        let id = b.get(at..at + 4)?;
        let size = u32_at(b, at + 4)?;
        let body = at + 8;
        if id == b"data" {
            return fmt.map(|f| (f, body, size));
        }
        if id == b"fmt " {
            // 1: integer PCM, the only kind the gateway sends.
            if u16_at(b, body)? != 1 {
                return None;
            }
            let f = Fmt { channels: u16_at(b, body + 2)?, sample_rate: u32_at(b, body + 4)?, bits: u16_at(b, body + 14)? };
            if f.channels == 0 || f.sample_rate == 0 || f.bits == 0 || !f.bits.is_multiple_of(8) {
                return None;
            }
            fmt = Some(f);
        }
        let size = usize::try_from(size).ok()?;
        at = body.checked_add(size)?.checked_add(size & 1)?;
    }
}

/// The 44-byte header of a PCM WAV with `data_len` bytes of samples.
pub fn canonical(f: Fmt, data_len: u32) -> [u8; 44] {
    let mut h = [0u8; 44];
    let block = f.channels * (f.bits / 8);
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data_len).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&f.channels.to_le_bytes());
    h[24..28].copy_from_slice(&f.sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&(f.sample_rate * u32::from(block)).to_le_bytes());
    h[32..34].copy_from_slice(&block.to_le_bytes());
    h[34..36].copy_from_slice(&f.bits.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_len.to_le_bytes());
    h
}

/// The whole of what the gateway sent, as a file whose lengths are right: the samples after the header (as many as the
/// `data` chunk declares when it says, else all), cut to whole frames.
pub fn finish(bytes: &[u8]) -> Result<(Vec<u8>, Fmt), &'static str> {
    let (f, start, declared) = header(bytes).ok_or("不是 WAV 声音")?;
    let rest = &bytes[start.min(bytes.len())..];
    let mut n = match usize::try_from(declared) {
        Ok(d) if declared != u32::MAX && d <= rest.len() => d,
        _ => rest.len(),
    };
    n -= n % f.block();
    let len = u32::try_from(n).ok().filter(|&n| n <= u32::MAX - 36).ok_or("声音太长")?;
    let mut out = Vec::with_capacity(44 + n);
    out.extend_from_slice(&canonical(f, len));
    out.extend_from_slice(&rest[..n]);
    Ok((out, f))
}

#[cfg(test)]
pub(crate) fn streamed_header(sample_rate: u32) -> Vec<u8> {
    let mut h = canonical(Fmt { channels: 1, sample_rate, bits: 16 }, 0).to_vec();
    h[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    h[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONO: Fmt = Fmt { channels: 1, sample_rate: 24000, bits: 16 };

    #[test]
    fn streamed_header_gets_its_lengths() {
        let mut b = streamed_header(24000);
        b.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let (out, f) = finish(&b).unwrap();
        assert_eq!(f, MONO);
        assert_eq!(out.len(), 50);
        assert_eq!(u32_at(&out, 4), Some(42));
        assert_eq!(u32_at(&out, 40), Some(6));
        assert_eq!(&out[44..], &[1, 2, 3, 4, 5, 6]);
        assert_eq!(header(&out), Some((MONO, 44, 6)));
    }

    #[test]
    fn odd_tail_dropped() {
        let mut b = streamed_header(24000);
        b.extend_from_slice(&[1, 2, 3]);
        let (out, _) = finish(&b).unwrap();
        assert_eq!(&out[44..], &[1, 2]);
        assert_eq!(u32_at(&out, 40), Some(2));
    }

    #[test]
    fn declared_length_is_kept_when_true() {
        let mut b = canonical(MONO, 2).to_vec();
        b.extend_from_slice(&[9, 9, 7, 7]);
        let (out, _) = finish(&b).unwrap();
        assert_eq!(&out[44..], &[9, 9]);
    }

    #[test]
    fn other_chunks_before_data() {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF\xff\xff\xff\xffWAVE");
        b.extend_from_slice(&canonical(MONO, 0)[12..36]);
        b.extend_from_slice(b"LIST");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]); // 3 bytes and the pad byte
        b.extend_from_slice(b"data");
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        b.extend_from_slice(&[5, 6]);
        let (out, f) = finish(&b).unwrap();
        assert_eq!((f, &out[44..]), (MONO, &[5u8, 6][..]));
    }

    #[test]
    fn not_pcm_wav_refused() {
        assert!(finish(b"{\"error\":1}").is_err());
        assert!(finish(&streamed_header(24000)[..30]).is_err());
        let mut float = streamed_header(24000);
        float[20] = 3;
        assert!(finish(&float).is_err());
        let mut no_fmt = b"RIFF\0\0\0\0WAVEdata\xff\xff\xff\xff".to_vec();
        no_fmt.extend_from_slice(&[1, 2]);
        assert!(finish(&no_fmt).is_err());
    }
}
