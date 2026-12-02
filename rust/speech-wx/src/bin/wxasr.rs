//! The engine on its own, before it goes into the app (after voicekey's `wtl`):
//!   wxasr <model dir> a.wav [b.wav ...]   decode each file offline and time it
//!   wxasr <model dir> --live a.wav        push at real-time pace, print the partials (the app's pacing)
//!   wxasr --unpack pack.apk <model dir>   unpack the official speech pack
//! Wav files: 16 kHz, mono, 16-bit.
//!
//! The offline mode can stage each file as a press would record it (short-utterance design,
//! docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md; scripts/wx-eval runs it), all in
//! milliseconds unless said: LEAD_MS / TAIL_MS of quiet before and after, CLIP_MS cut from the start and
//! CUT_END_MS from the end of the speech, GAIN_DB on the speech, and NOISE (RMS, 16-bit) of room noise over it all.
//! PARTIAL=1 prints the partial over all the audio instead of the final.
use rapp_speech_wx::{pack, Model, Session, Stream};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

fn wav(path: &str) -> Vec<i16> {
    hound::WavReader::open(path)
        .expect("open wav")
        .samples::<i16>()
        .map(|s| s.expect("wav sample"))
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: wxasr <model dir> a.wav ... | <model dir> --live a.wav | --unpack pack.apk <model dir>");
        std::process::exit(2);
    }
    if args[0] == "--unpack" {
        let t = Instant::now();
        pack::unpack(args[1].as_ref(), args[2].as_ref()).expect("unpack");
        println!("unpacked in {:.1}s", t.elapsed().as_secs_f64());
        return;
    }
    let t = Instant::now();
    let m = Arc::new(Model::load(args[0].as_ref()).expect("load model"));
    eprintln!("load {:.0}ms", t.elapsed().as_secs_f64() * 1e3);
    if args[1] == "--live" {
        let pcm = wav(&args[2]);
        let (tx, rx) = mpsc::channel::<Vec<i16>>();
        let t = Instant::now();
        let feed = std::thread::spawn(move || {
            for (i, c) in pcm.chunks(320).enumerate() {
                let due = Duration::from_millis(20 * i as u64);
                if let Some(wait) = due.checked_sub(t.elapsed()) {
                    std::thread::sleep(wait);
                }
                let _ = tx.send(c.to_vec());
            }
            Instant::now()
        });
        let mut s = Session::new(m);
        while let Ok(f) = rx.recv() {
            s.push(&f);
            while let Ok(f) = rx.try_recv() {
                s.push(&f);
            }
            if let Some(p) = s.partial() {
                println!("… {:.2}s {p}", t.elapsed().as_secs_f64());
            }
        }
        let text = s.finish();
        let end = feed.join().expect("feeder");
        println!(
            "FINAL +{:.0}ms after audio end ({:.2}s) {text}",
            end.elapsed().as_secs_f64() * 1e3,
            t.elapsed().as_secs_f64()
        );
        return;
    }
    let envn = |k: &str| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0)
    };
    let gain_db = std::env::var("GAIN_DB")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.0);
    let partial = envn("PARTIAL") == 1;
    let (lead, tail, clip, noise) = (
        envn("LEAD_MS") * 16,
        envn("TAIL_MS") * 16,
        envn("CLIP_MS") * 16,
        envn("NOISE"),
    );
    for f in &args[1..] {
        let sp = wav(f);
        let cut = envn("CUT_END_MS") * 16;
        let sp = &sp[clip.min(sp.len())..sp.len().saturating_sub(cut).max(clip.min(sp.len()))];
        let mut seed: u64 = 0x9e3779b97f4a7c15;
        let mut gauss = || {
            let mut s = 0.0;
            for _ in 0..12 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                s += (seed >> 11) as f64 / (1u64 << 53) as f64;
            }
            s - 6.0
        };
        let mut pcm: Vec<i16> = vec![0; lead];
        pcm.extend_from_slice(sp);
        pcm.resize(pcm.len() + tail, 0);
        let gain = 10f64.powf(gain_db / 20.0);
        for v in pcm.iter_mut() {
            *v = (*v as f64 * gain + gauss() * noise as f64)
                .round()
                .clamp(-32768.0, 32767.0) as i16;
        }
        let t = Instant::now();
        let mut s = Stream::new(m.clone());
        for c in pcm.chunks(320) {
            s.push(c);
        }
        // PARTIAL=1: what the bubble showed last (the partial on all the audio) instead of the final.
        let txt = if partial { s.partial() } else { s.finish() };
        let name = std::path::Path::new(f)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        println!(
            "{name} audio {:.2}s {:.0}ms\t{txt}",
            pcm.len() as f64 / 16000.0,
            t.elapsed().as_secs_f64() * 1e3
        );
    }
}
