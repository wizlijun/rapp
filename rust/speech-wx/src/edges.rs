//! Where the speech is in one recording, and the audio the whole-segment final decodes (short-utterance design,
//! docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md).
//!
//! A hold-to-talk press usually starts with quiet: the press itself, then a breath before the first word. The
//! model reads that quiet badly at the start of a segment, and a two-character phrase has no later words to
//! recover from: on the design's synthetic phrases (§3), 0.4 s of leading quiet took the character error rate from
//! about 38 % (no leading quiet) to 52 %. So the final decodes the audio from just before the speech starts. A press
//! released as the last word ends has no quiet after it, which costs the last character as often; the quiet
//! dropped from the front, the room's own noise, is put after the speech instead.
//!
//! The detection is energy against the recording's own noise floor, so it needs no calibration per microphone;
//! a recording without a clear floor-to-speech range (all speech, all quiet, a very noisy room) is left as it is.

use std::borrow::Cow;

/// Samples per analysis frame: 10 ms at 16 kHz.
const FRAME: usize = 160;
/// Audio kept before the detected onset, so a soft first consonant is never cut (75 ms; 25 ms already cost
/// accuracy on phrases said at once, 50–75 ms did not).
const KEEP: usize = 75 * 16;
/// A frame is speech when it is this many dB above the floor (the quietest tenth of the frames).
const OVER_DB: f64 = 10.0;
/// Below this floor-to-peak range the recording has no clear quiet part to measure against.
const RANGE_DB: f64 = 16.0;
/// Speech means this many speech frames in a row: a click or a single loud frame is not an onset.
const RUN: usize = 3;
/// Quiet wanted after the last speech frame (250 ms); what is missing is filled from the dropped leading quiet.
const TAIL: usize = 250 * 16;
/// The least leading quiet worth reusing as the tail (100 ms).
const MIN_NOISE: usize = 100 * 16;

/// The speech in a recording, in samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edges {
    /// Where the first speech frame starts.
    pub onset: usize,
    /// Where the last speech frame ends.
    pub end: usize,
}

/// Per-frame energy in dB (mean square of the 16-bit samples, floored at 0 dB).
fn levels(pcm: &[i16]) -> Vec<f64> {
    pcm.as_chunks::<FRAME>()
        .0
        .iter()
        .map(|c| {
            let ms = c.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / FRAME as f64;
            10.0 * ms.max(1.0).log10()
        })
        .collect()
}

/// The speech's edges, or None when the recording has no clear quiet-to-speech range.
pub fn edges(pcm: &[i16]) -> Option<Edges> {
    let db = levels(pcm);
    if db.len() < 2 * RUN + 4 {
        return None;
    }
    let mut sorted = db.clone();
    sorted.sort_by(f64::total_cmp);
    let floor = sorted[sorted.len() / 10];
    let peak = sorted[sorted.len() - 1];
    if peak - floor < RANGE_DB {
        return None;
    }
    let loud = |i: usize| db[i..i + RUN].iter().all(|&v| v > floor + OVER_DB);
    let first = (0..=db.len() - RUN).find(|&i| loud(i))?;
    let last = (0..=db.len() - RUN).rev().find(|&i| loud(i))? + RUN;
    Some(Edges {
        onset: first * FRAME,
        end: last * FRAME,
    })
}

/// The audio the final decodes, and a partial before the first committed block: from [KEEP] before the onset, with the quiet after the speech topped up to [TAIL]
/// from the dropped leading quiet when there is enough of it. Unchanged when [edges] finds nothing, or when
/// there is nothing to drop.
pub fn shape(pcm: &[i16]) -> Cow<'_, [i16]> {
    let Some(e) = edges(pcm) else {
        return Cow::Borrowed(pcm);
    };
    let from = e.onset.saturating_sub(KEEP);
    if from == 0 {
        return Cow::Borrowed(pcm);
    }
    let mut out = pcm[from..].to_vec();
    let noise = &pcm[..from];
    let want = TAIL.saturating_sub(pcm.len() - e.end);
    if want > 0 && noise.len() >= MIN_NOISE {
        let mut added = 0;
        while added < want {
            let take = (want - added).min(noise.len());
            out.extend_from_slice(&noise[noise.len() - take..]);
            added += take;
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise of about `amp` RMS.
    fn noise(n: usize, amp: f64, seed: &mut u64) -> Vec<i16> {
        (0..n)
            .map(|_| {
                *seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let u = (*seed >> 11) as f64 / (1u64 << 53) as f64;
                ((u * 2.0 - 1.0) * amp * 3f64.sqrt()) as i16
            })
            .collect()
    }

    /// A 300 Hz tone of about `amp` RMS standing in for speech.
    fn tone(n: usize, amp: f64) -> Vec<i16> {
        (0..n)
            .map(|i| {
                ((i as f64 * 2.0 * std::f64::consts::PI * 300.0 / 16000.0).sin()
                    * amp
                    * 2f64.sqrt()) as i16
            })
            .collect()
    }

    /// `lead` ms of room noise, `speech` ms of tone (over the same noise), `tail` ms of noise.
    fn press(lead: usize, speech: usize, tail: usize) -> Vec<i16> {
        let mut seed = 7;
        let mut v = noise(lead * 16, 30.0, &mut seed);
        let s = tone(speech * 16, 3000.0);
        let n = noise(speech * 16, 30.0, &mut seed);
        v.extend(s.iter().zip(&n).map(|(a, b)| a.saturating_add(*b)));
        v.extend(noise(tail * 16, 30.0, &mut seed));
        v
    }

    #[test]
    fn finds_the_speech_within_a_frame() {
        let e = edges(&press(400, 500, 100)).expect("speech");
        assert!(e.onset.abs_diff(400 * 16) <= FRAME, "{e:?}");
        assert!(e.end.abs_diff(900 * 16) <= FRAME, "{e:?}");
    }

    #[test]
    fn drops_leading_quiet_but_keeps_75_ms_before_the_onset() {
        let pcm = press(400, 500, 300);
        let e = edges(&pcm).unwrap();
        let out = shape(&pcm);
        assert_eq!(
            &out[..],
            &pcm[e.onset - KEEP..],
            "enough quiet after: nothing added"
        );
    }

    #[test]
    fn tops_the_quiet_after_the_speech_up_to_250_ms_from_the_dropped_quiet() {
        let pcm = press(400, 500, 50);
        let e = edges(&pcm).unwrap();
        let out = shape(&pcm);
        let kept = pcm.len() - (e.onset - KEEP);
        assert_eq!(out.len(), kept + TAIL - (pcm.len() - e.end));
        assert_eq!(&out[..kept], &pcm[e.onset - KEEP..]);
        let dropped = &pcm[..e.onset - KEEP];
        assert_eq!(&out[kept..], &dropped[dropped.len() - (out.len() - kept)..]);
    }

    #[test]
    fn repeats_short_leading_quiet_to_fill_the_tail() {
        let pcm = press(250, 500, 0);
        let out = shape(&pcm);
        let e = edges(&pcm).unwrap();
        let kept = pcm.len() - (e.onset - KEEP);
        assert_eq!(out.len() - kept, TAIL - (pcm.len() - e.end));
    }

    #[test]
    fn speech_from_the_first_sample_is_left_alone() {
        let pcm = press(0, 500, 0);
        assert!(matches!(shape(&pcm), Cow::Borrowed(_)));
        let pcm = press(50, 500, 0);
        assert!(
            matches!(shape(&pcm), Cow::Borrowed(_)),
            "less than 75 ms before the onset"
        );
    }

    #[test]
    fn too_little_dropped_quiet_adds_no_tail() {
        let pcm = press(150, 500, 0);
        let e = edges(&pcm).unwrap();
        let out = shape(&pcm);
        assert_eq!(
            &out[..],
            &pcm[e.onset - KEEP..],
            "75 ms dropped is under 100 ms"
        );
    }

    #[test]
    fn no_clear_range_is_left_alone() {
        let mut seed = 1;
        let quiet = noise(16000, 30.0, &mut seed);
        assert_eq!(edges(&quiet), None);
        assert!(matches!(shape(&quiet), Cow::Borrowed(_)));
        assert_eq!(edges(&tone(16000, 3000.0)), None, "all speech");
        assert_eq!(edges(&[]), None);
    }

    #[test]
    fn a_click_is_not_an_onset() {
        let mut pcm = press(400, 500, 300);
        for v in &mut pcm[100 * 16..100 * 16 + FRAME] {
            *v = 20000;
        }
        let e = edges(&pcm).unwrap();
        assert!(e.onset.abs_diff(400 * 16) <= FRAME, "{e:?}");
    }
}
