//! The features X-ASR was trained on: Kaldi's 80-bin log mel filterbank over 25 ms windows every 10 ms, with
//! samples in -1..1, DC removed, 0.97 pre-emphasis, the "povey" window, 20..7600 Hz and `snip_edges = false`
//! (frames centred on their 10 ms, the signal mirrored at its ends).
use std::sync::OnceLock;

pub const BINS: usize = 80;
const WIN: usize = 400;
const HOP: usize = 160;
const FFT: usize = 512;
const LOW: f64 = 20.0;
const HIGH: f64 = 7600.0;

struct Tables {
    window: [f64; WIN],
    /// e^(-2πik/FFT) for k < FFT/2.
    twiddle: Vec<(f64, f64)>,
    /// Each bin's first FFT line and its weights from there.
    mel: Vec<(usize, Vec<f64>)>,
}

fn mel(hz: f64) -> f64 {
    1127.0 * (1.0 + hz / 700.0).ln()
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let tau = std::f64::consts::TAU;
        let window = std::array::from_fn(|i| {
            (0.5 - 0.5 * (tau * i as f64 / (WIN - 1) as f64).cos()).powf(0.85)
        });
        let twiddle = (0..FFT / 2)
            .map(|k| {
                let a = -tau * k as f64 / FFT as f64;
                (a.cos(), a.sin())
            })
            .collect();
        let (lo, hi) = (mel(LOW), mel(HIGH));
        let step = (hi - lo) / (BINS + 1) as f64;
        let mel = (0..BINS)
            .map(|b| {
                let left = lo + b as f64 * step;
                let (centre, right) = (left + step, left + 2.0 * step);
                let mut first = 0;
                let mut w = Vec::new();
                for k in 0..FFT / 2 {
                    let m = mel(k as f64 * 16000.0 / FFT as f64);
                    if m > left && m < right {
                        if w.is_empty() {
                            first = k;
                        }
                        w.push(if m <= centre {
                            (m - left) / step
                        } else {
                            (right - m) / step
                        });
                    }
                }
                (first, w)
            })
            .collect();
        Tables {
            window,
            twiddle,
            mel,
        }
    })
}

/// In-place radix-2 FFT of FFT points.
fn fft(re: &mut [f64; FFT], im: &mut [f64; FFT], tw: &[(f64, f64)]) {
    let bits = FFT.trailing_zeros();
    for i in 0..FFT {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= FFT {
        for start in (0..FFT).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = tw[k * (FFT / len)];
                let (a, b) = (start + k, start + k + len / 2);
                let (r, i) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - r, im[a] - i);
                re[a] += r;
                im[a] += i;
            }
        }
        len *= 2;
    }
}

fn frame(x: &[f64; WIN], out: &mut Vec<f32>) {
    let t = tables();
    let mean = x.iter().sum::<f64>() / WIN as f64;
    let mut re = [0.0; FFT];
    let mut im = [0.0; FFT];
    for i in 0..WIN {
        let before = x[i.saturating_sub(1)] - mean;
        re[i] = (x[i] - mean - 0.97 * before) * t.window[i];
    }
    fft(&mut re, &mut im, &t.twiddle);
    for (first, w) in &t.mel {
        let e: f64 = w
            .iter()
            .enumerate()
            .map(|(i, w)| w * (re[first + i].powi(2) + im[first + i].powi(2)))
            .sum();
        out.push(e.max(f64::from(f32::EPSILON)).ln() as f32);
    }
}

/// Audio in, frames out, as they become complete.
#[derive(Default)]
pub struct Fbank {
    /// Samples still needed, the first one being sample `from` of the recording.
    pcm: Vec<i16>,
    from: usize,
    frames: usize,
}

impl Fbank {
    /// Appends to `out` (BINS values a frame) every frame whose window has been heard whole.
    pub fn push(&mut self, pcm: &[i16], out: &mut Vec<f32>) {
        self.pcm.extend_from_slice(pcm);
        loop {
            // The window of frame n starts here, before the recording for the first one.
            let start = (self.frames * HOP + HOP / 2) as isize - (WIN / 2) as isize;
            if start + WIN as isize > (self.from + self.pcm.len()) as isize {
                break;
            }
            let x = std::array::from_fn(|i| {
                let at = start + i as isize;
                // Mirrored at the start: sample -1 is sample 0.
                let at = if at < 0 { -at - 1 } else { at } as usize;
                f64::from(self.pcm[at - self.from]) / 32768.0
            });
            frame(&x, out);
            self.frames += 1;
        }
        let next = (self.frames * HOP + HOP / 2).saturating_sub(WIN / 2);
        // The first frames mirror the first samples: they go once those frames are done.
        if self.frames > 1 && next > self.from {
            let drop = (next - self.from).min(self.pcm.len());
            self.pcm.drain(..drop);
            self.from += drop;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, n: usize) -> Vec<i16> {
        (0..n)
            .map(|i| ((i as f64 * std::f64::consts::TAU * hz / 16000.0).sin() * 8000.0) as i16)
            .collect()
    }

    #[test]
    fn chunking_does_not_change_the_frames() {
        let pcm = tone(440.0, 16000);
        let (mut whole, mut parts) = (Vec::new(), Vec::new());
        Fbank::default().push(&pcm, &mut whole);
        let mut f = Fbank::default();
        for c in pcm.chunks(77) {
            f.push(c, &mut parts);
        }
        assert_eq!(whole, parts);
        // 1 s is 100 centred frames; the last needs 40 more samples than there are.
        assert_eq!(whole.len(), 99 * BINS);
    }

    /// Against kaldi-native-fbank 1.23.3 with the same options.
    #[test]
    fn matches_kaldi() {
        let pcm: Vec<i16> = (0..4000)
            .map(|i| (i * 7919 % 2000 - 1000 + i / 7 % 50 * 20) as i16)
            .collect();
        let mut out = Vec::new();
        Fbank::default().push(&pcm, &mut out);
        assert_eq!(out.len(), 24 * BINS);
        for (n, want) in [
            (0, [-7.9369, -8.1217, -1.6962, -5.2135, -1.4008, -2.5131]),
            (1, [-7.0033, -6.7675, -1.2146, -5.2515, -1.4006, -2.3064]),
            (20, [-7.5662, -8.141, -1.1818, -5.1205, -1.2846, -2.5062]),
        ] {
            for (b, want) in [0, 1, 20, 40, 60, 79].into_iter().zip(want) {
                let got = out[n * BINS + b];
                assert!(
                    (got - want).abs() < 0.01,
                    "frame {n} bin {b}: {got}, not {want}"
                );
            }
        }
    }

    #[test]
    fn silence_is_the_floor() {
        let mut out = Vec::new();
        Fbank::default().push(&[0; 1600], &mut out);
        assert!(out.iter().all(|&v| v == f32::EPSILON.ln()));
    }

    #[test]
    fn a_tone_peaks_in_its_bin() {
        let mut out = Vec::new();
        Fbank::default().push(&tone(1000.0, 4000), &mut out);
        let f = &out[10 * BINS..11 * BINS];
        let peak = (0..BINS).max_by(|&a, &b| f[a].total_cmp(&f[b])).unwrap();
        let step = (mel(HIGH) - mel(LOW)) / (BINS + 1) as f64;
        let centre = mel(LOW) + (peak + 1) as f64 * step;
        assert!((centre - mel(1000.0)).abs() <= step, "bin {peak}");
    }
}
