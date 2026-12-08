//! The engine on its own: `xasr <model dir> a.wav ...` decodes each file as a press would stream it and times it;
//! `xasr --unpack <pack> <model dir>` unpacks a download. Wav files: 16 kHz, mono, 16-bit.
use rapp_speech_xasr::{pack, Model, Stream};
use std::sync::Arc;
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        anyhow::bail!("usage: xasr <model dir> a.wav ... | xasr --unpack <pack> <model dir>");
    }
    let t = Instant::now();
    if args[0] == "--unpack" {
        pack::unpack(args[1].as_ref(), args[2].as_ref())?;
        println!("unpacked in {:.1}s", t.elapsed().as_secs_f64());
        return Ok(());
    }
    let model = Arc::new(Model::load(args[0].as_ref())?);
    eprintln!("load {}ms", t.elapsed().as_millis());
    for f in &args[1..] {
        let pcm = hound::WavReader::open(f)?
            .samples::<i16>()
            .collect::<Result<Vec<_>, _>>()?;
        let t = Instant::now();
        let mut s = Stream::new(model.clone())?;
        let (mut first, mut worst) = (None, 0);
        for (i, c) in pcm.chunks(320).enumerate() {
            let t = Instant::now();
            s.push(c)?;
            worst = worst.max(t.elapsed().as_millis());
            if s.partial().is_some() && first.is_none() {
                first = Some((i + 1) * 20);
            }
        }
        let end = Instant::now();
        let text = s.finish()?;
        println!(
            "{f} audio {:.2}s total {}ms chunk {worst}ms final {}ms first {}ms\t{text}",
            pcm.len() as f64 / 16000.0,
            t.elapsed().as_millis(),
            end.elapsed().as_millis(),
            first.unwrap_or(0),
        );
    }
    Ok(())
}
