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
    pub fn block(self) -> usize {
        usize::from(self.channels) * usize::from(self.bits / 8)
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// How far the start of a stream has come as a WAV header (speak-empty).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Head {
    /// So far it could be one: more bytes are needed.
    More,
    /// It is not a PCM WAV, whatever comes next.
    Bad,
    /// The format, where the samples start and the length the `data` chunk declares.
    Ok(Fmt, usize, u32),
}

/// A header longer than this is not one the gateway sends.
const HEAD_CAP: usize = 4096;

/// What the first bytes `b` of a stream are: told apart are a header not yet whole (`More`) and one that never will be.
pub fn head(b: &[u8]) -> Head {
    // "RIFF", any length, "WAVE".
    for (i, want) in b"RIFF\0\0\0\0WAVE".iter().enumerate() {
        match b.get(i) {
            None => return Head::More,
            Some(c) if !(4..8).contains(&i) && c != want => return Head::Bad,
            Some(_) => {}
        }
    }
    let mut at = 12usize;
    let mut fmt = None;
    loop {
        if at > HEAD_CAP {
            return Head::Bad;
        }
        let (Some(id), Some(size)) = (b.get(at..at + 4), u32_at(b, at + 4)) else { return Head::More };
        let body = at + 8;
        if id == b"data" {
            return fmt.map_or(Head::Bad, |f| Head::Ok(f, body, size));
        }
        if id == b"fmt " {
            let (Some(kind), Some(channels), Some(sample_rate), Some(bits)) = (u16_at(b, body), u16_at(b, body + 2), u32_at(b, body + 4), u16_at(b, body + 14)) else {
                return Head::More;
            };
            // 1: integer PCM, the only kind the gateway sends.
            if kind != 1 || channels == 0 || sample_rate == 0 || bits == 0 || !bits.is_multiple_of(8) {
                return Head::Bad;
            }
            fmt = Some(Fmt { channels, sample_rate, bits });
        }
        let Some(next) = usize::try_from(size).ok().and_then(|s| body.checked_add(s)?.checked_add(s & 1)) else { return Head::Bad };
        at = next;
    }
}

/// The format, where the samples start and the length the `data` chunk declares; None when `b` is not a PCM WAV.
pub fn header(b: &[u8]) -> Option<(Fmt, usize, u32)> {
    match head(b) {
        Head::Ok(f, start, declared) => Some((f, start, declared)),
        Head::More | Head::Bad => None,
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
    fn head_tells_more_from_bad() {
        let h = streamed_header(24000);
        for n in [0, 1, 4, 11, 12, 20, 35, 43] {
            assert_eq!(head(&h[..n]), Head::More, "{n} bytes");
        }
        assert_eq!(head(&h), Head::Ok(MONO, 44, u32::MAX));
        assert_eq!(head(b"{"), Head::Bad);
        assert_eq!(head(b"RIFX"), Head::Bad);
        assert_eq!(head(b"RIFF\xff\xff\xff\xffWAVX"), Head::Bad);
        assert_eq!(head(&[b'A'; 200]), Head::Bad);
        let mut float = h.clone();
        float[20] = 3;
        assert_eq!(head(&float), Head::Bad);
        // A chunk that would end past the cap: never a header.
        let mut big = h[..12].to_vec();
        big.extend_from_slice(b"LIST");
        big.extend_from_slice(&5000u32.to_le_bytes());
        assert_eq!(head(&big), Head::Bad);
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
