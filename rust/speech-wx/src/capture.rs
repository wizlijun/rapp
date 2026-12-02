//! Keeping recordings for a check on real voices (voice-ready design §3.4,
//! docs/superpowers/specs/2026-12-02-rapp-voice-ready-design.md). Off unless the user makes a `wx-capture` folder
//! next to the model's folder; then each finished recording of up to 20 s is kept there as `<ms>.wav` (16 kHz mono,
//! as recorded, before any trimming) with a line `<file>\t<final text>\n` in `index.tsv`. Deleting the folder
//! stops it. Nothing leaves the device. A failed write loses only that recording.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder's name, next to the model's.
pub const DIR: &str = "wx-capture";

/// The capture folder for the model in `model_dir`, when the user has made it.
pub fn dir_for(model_dir: &Path) -> Option<PathBuf> {
    let d = model_dir.with_file_name(DIR);
    d.is_dir().then_some(d)
}

/// A 16 kHz mono 16-bit wav file.
fn wav(pcm: &[i16]) -> Vec<u8> {
    let data = (pcm.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + pcm.len() * 2);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&16000u32.to_le_bytes());
    b.extend_from_slice(&32000u32.to_le_bytes()); // bytes per second
    b.extend_from_slice(&2u16.to_le_bytes()); // block align
    b.extend_from_slice(&16u16.to_le_bytes()); // bits
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in pcm {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}

/// Keeps one recording and its final text in `dir`; returns the file's name. Nothing for empty audio.
pub fn save(dir: &Path, pcm: &[i16], text: &str) -> io::Result<Option<String>> {
    if pcm.is_empty() {
        return Ok(None);
    }
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut name = format!("{ms}.wav");
    let mut n = 1;
    while dir.join(&name).exists() {
        name = format!("{ms}-{n}.wav");
        n += 1;
    }
    fs::write(dir.join(&name), wav(pcm))?;
    let line = format!("{name}\t{}\n", text.replace(['\t', '\n', '\r'], " "));
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("index.tsv"))?
        .write_all(line.as_bytes())?;
    Ok(Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_when_the_folder_is_there() {
        let t = tempfile::tempdir().unwrap();
        let model = t.path().join("wx-asr");
        fs::create_dir(&model).unwrap();
        assert_eq!(dir_for(&model), None);
        fs::create_dir(t.path().join(DIR)).unwrap();
        assert_eq!(dir_for(&model), Some(t.path().join(DIR)));
    }

    #[test]
    fn keeps_the_audio_as_wav_and_the_text_in_the_index() {
        let t = tempfile::tempdir().unwrap();
        let pcm: Vec<i16> = (0..1600).map(|i| (i % 100) as i16 - 50).collect();
        let a = save(t.path(), &pcm, "好的。").unwrap().unwrap();
        let b = save(t.path(), &pcm, "两行\t不\n乱").unwrap().unwrap();
        assert_ne!(a, b);
        let bytes = fs::read(t.path().join(&a)).unwrap();
        assert_eq!(bytes.len(), 44 + 3200);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 16000);
        let back: Vec<i16> = bytes[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c))
            .collect();
        assert_eq!(back, pcm);
        let index = fs::read_to_string(t.path().join("index.tsv")).unwrap();
        assert_eq!(index, format!("{a}\t好的。\n{b}\t两行 不 乱\n"));
    }

    #[test]
    fn no_audio_keeps_nothing() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(save(t.path(), &[], "x").unwrap(), None);
        assert!(!t.path().join("index.tsv").exists());
    }
}
