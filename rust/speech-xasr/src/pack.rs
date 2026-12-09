//! The model's download: sherpa-onnx's int8 export of X-ASR-zh-en (Apache-2.0). `URL` is our site's, which redirects to
//! that project's own release or to a copy that is fast where the user is (website/resources.mjs). The model is never in
//! the app, the repository or on our servers; the user starts the download, and only a file with `SHA256` is used.
use crate::model::{install, Model, TOKENS};
use anyhow::{bail, Result};
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::Path;

pub const URL: &str = "https://rapphub.com/dl/x-asr-zh-en-480ms-int8-2026-06-05.tar.bz2";
pub const SIZE: u64 = 133_895_136;
pub const SHA256: &str = "fa5f63d618e5a01526e275a358bb7772e403f84808a4769fba52cffd8160bf74";

/// The pack's files that are used: the encoder, the decoder, the joiner and the tokens.
const FILES: [&str; 4] = [
    "encoder.int8.onnx",
    "decoder.onnx",
    "joiner.int8.onnx",
    TOKENS,
];

/// Unpacks the files the engine needs into `dir`: into `dir.tmp` first, renamed once the model loads, so a `dir`
/// that is there stays when the pack is bad. Only plain files with the expected names are written, whatever paths
/// the archive has.
pub fn unpack(pack: &Path, dir: &Path) -> Result<()> {
    let tmp = dir.with_extension("tmp");
    let r = unpack_to(pack, &tmp).and_then(|()| {
        let graphs = [0, 1, 2].map(|i| tmp.join(FILES[i]));
        install([&graphs[0], &graphs[1], &graphs[2]], &tmp)?;
        for g in &graphs {
            fs::remove_file(g)?;
        }
        drop(Model::load(&tmp)?);
        let _ = fs::remove_dir_all(dir);
        Ok(fs::rename(&tmp, dir)?)
    });
    if r.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    r
}

fn unpack_to(pack: &Path, tmp: &Path) -> Result<()> {
    let _ = fs::remove_dir_all(tmp);
    fs::create_dir_all(tmp)?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(BufReader::new(File::open(
        pack,
    )?)));
    let mut found = 0;
    for e in tar.entries()? {
        let mut e = e?;
        let name = e
            .path()?
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let Some(name) = name.filter(|n| FILES.contains(&n.as_str())) else {
            continue;
        };
        if e.header().entry_type().is_file() {
            io::copy(&mut e, &mut File::create_new(tmp.join(name))?)?;
            found += 1;
        }
    }
    if found != FILES.len() {
        bail!("the pack has {found} of the model's {} files", FILES.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(path: &Path, files: &[&str]) {
        let mut t = tar::Builder::new(bzip2::write::BzEncoder::new(
            File::create(path).unwrap(),
            bzip2::Compression::fast(),
        ));
        for f in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(1);
            h.set_mode(0o644);
            t.append_data(&mut h, format!("x-asr/{f}"), &b"x"[..])
                .unwrap();
        }
        t.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn takes_only_the_models_files() {
        let t = tempfile::tempdir().unwrap();
        let (p, tmp) = (t.path().join("a.part"), t.path().join("a.tmp"));
        let mut files = FILES.to_vec();
        files.push("test_onnx.py");
        pack(&p, &files);
        unpack_to(&p, &tmp).unwrap();
        assert_eq!(fs::read_dir(&tmp).unwrap().count(), FILES.len());
    }

    #[test]
    fn a_bad_pack_leaves_the_old_model_and_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        let (p, dir) = (t.path().join("a.part"), t.path().join("x-asr"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("tokens.txt"), "old").unwrap();
        fs::write(&p, "junk").unwrap();
        assert!(unpack(&p, &dir).is_err());
        pack(&p, &FILES[1..]);
        assert!(unpack(&p, &dir).is_err());
        // All there, but not a model.
        pack(&p, &FILES);
        assert!(unpack(&p, &dir).is_err());
        assert_eq!(fs::read_to_string(dir.join("tokens.txt")).unwrap(), "old");
        assert!(!dir.with_extension("tmp").exists());
    }
}
