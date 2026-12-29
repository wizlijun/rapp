//! The round table's export, read for a phone (round-table iOS spec §8.2): two read-only `chat` acts. `rt_index` gives
//! `~/.rapp-roundtable/export/index.json`; `rt_file` a piece of one of its files, in base64. The home is the one of the
//! uid this service runs as (the owner's in both install modes), handed in: never read here.

use rapp_net::line::{err, ok};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The most `rt_file` gives at once: 256 KiB, about 350 KB in base64, well under the hub's 1 MiB line for `chat`.
pub const CHUNK_MAX: u64 = 262_144;

/// Where the export is, under the home.
fn export(home: &Path) -> PathBuf {
    home.join(".rapp-roundtable").join("export")
}

/// `{ok, index}` with the export's `index.json`; `none` when there is no export, `bad index` when it is no JSON.
pub fn index(home: &Path) -> Value {
    let Ok(text) = std::fs::read(export(home).join("index.json")) else { return err("none") };
    match serde_json::from_slice::<Value>(&text) {
        Ok(index) => ok(json!({"index": index})),
        Err(_) => err("bad index"),
    }
}

/// `len` bytes (at most [`CHUNK_MAX`]) of the export's file `name` from `from`, in base64, with its whole size. A name
/// that is not `<sha256>.<png|webp|p2lrt>`, or that leads out of `files/`, is refused (`usage`); a missing one is `none`.
pub fn file(home: &Path, name: &str, from: u64, len: u64) -> Value {
    use std::io::{Read, Seek, SeekFrom};
    if !named_right(name) {
        return err("usage");
    }
    let dir = export(home).join("files");
    let at = dir.join(name);
    if std::fs::symlink_metadata(&at).is_err() {
        return err("none");
    }
    // Links are followed, but only to what stays in `files/`.
    let (Ok(dir), Ok(real)) = (std::fs::canonicalize(&dir), std::fs::canonicalize(&at)) else { return err("usage") };
    if !real.starts_with(&dir) || !real.is_file() {
        return err("usage");
    }
    let Ok(mut f) = std::fs::File::open(&real) else { return err("none") };
    let Ok(size) = f.metadata().map(|m| m.len()) else { return err("none") };
    let mut buf = Vec::new();
    if from < size {
        let read = f.seek(SeekFrom::Start(from)).and_then(|_| f.take(len.min(CHUNK_MAX)).read_to_end(&mut buf));
        if read.is_err() {
            return err("none");
        }
    }
    ok(json!({"data": data_encoding::BASE64.encode(&buf), "size": size}))
}

/// `<64 lower-case hex>.<png|webp|p2lrt>`: the export's names, nothing else (no path, no other file).
fn named_right(name: &str) -> bool {
    let Some((hash, ext)) = name.split_once('.') else { return false };
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && matches!(ext, "png" | "webp" | "p2lrt")
}

/// The home of the uid this service runs as, from the user database (launchd may not set `HOME`); else `HOME`. Never
/// the console user's (`ai_usage`'s, in system mode): the export read is the owner's own (round-table iOS spec §8.2).
pub fn own_home() -> Option<PathBuf> {
    #[cfg(unix)]
    if let Some(h) = home_of_uid() {
        return Some(h);
    }
    rapp_net::config::user_home()
}

#[cfg(unix)]
fn home_of_uid() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: a zeroed passwd is a valid out-parameter; getpwuid_r fills it with pointers into `buf`.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call and `buf.len()` is its size.
    let rc = unsafe { libc::getpwuid_r(libc::getuid(), &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() || pw.pw_dir.is_null() {
        return None;
    }
    // SAFETY: pw_dir points into `buf`, NUL-terminated by getpwuid_r.
    let dir = unsafe { std::ffi::CStr::from_ptr(pw.pw_dir) };
    let dir = PathBuf::from(std::ffi::OsStr::from_bytes(dir.to_bytes()));
    dir.is_absolute().then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn files(home: &Path) -> PathBuf {
        let d = export(home).join("files");
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn decoded(v: &Value) -> Vec<u8> {
        data_encoding::BASE64.decode(v["data"].as_str().unwrap().as_bytes()).unwrap()
    }

    #[test]
    fn no_export_is_none() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(index(home.path()), err("none"));
        // The folder alone is no export either.
        files(home.path());
        assert_eq!(index(home.path()), err("none"));
    }

    #[test]
    fn the_index_comes_back_as_json() {
        let home = tempfile::tempdir().unwrap();
        files(home.path());
        let idx = json!({"v": 1, "made_at": "2026-12-28T10:02:11Z", "recruit": null, "packs": {}});
        std::fs::write(export(home.path()).join("index.json"), idx.to_string()).unwrap();
        assert_eq!(index(home.path()), json!({"ok": true, "index": idx}));
        std::fs::write(export(home.path()).join("index.json"), "{half").unwrap();
        assert_eq!(index(home.path()), err("bad index"));
    }

    #[test]
    fn names_outside_the_pattern_are_refused() {
        let home = tempfile::tempdir().unwrap();
        let d = files(home.path());
        std::fs::write(export(home.path()).join("a.png"), "x").unwrap();
        std::fs::write(d.join(format!("{HEX}.txt")), "x").unwrap();
        let upper = format!("{}.png", HEX.to_uppercase());
        std::fs::write(d.join(&upper), "x").unwrap();
        let short = format!("{}.png", &HEX[1..]);
        std::fs::write(d.join(&short), "x").unwrap();
        for name in ["../a.png", &upper, &format!("{HEX}.txt"), &short, "", &format!("{HEX}.png/"), &format!("x/{HEX}.png"), &format!("{HEX}.png.png")] {
            assert_eq!(file(home.path(), name, 0, 10), err("usage"), "{name}");
        }
        // A good name that is not there.
        assert_eq!(file(home.path(), &format!("{HEX}.webp"), 0, 10), err("none"));
    }

    #[test]
    fn a_chunk_and_the_size() {
        let home = tempfile::tempdir().unwrap();
        let bytes: Vec<u8> = (0..600_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(files(home.path()).join(format!("{HEX}.p2lrt")), &bytes).unwrap();
        let name = format!("{HEX}.p2lrt");
        let v = file(home.path(), &name, 0, 262_144);
        assert_eq!((v["ok"].clone(), v["size"].clone()), (json!(true), json!(600_000)), "{}", v["error"]);
        assert_eq!(decoded(&v), bytes[..262_144]);
        // The last piece is what is left.
        let v = file(home.path(), &name, 524_288, 262_144);
        assert_eq!(decoded(&v), bytes[524_288..]);
    }

    #[test]
    fn len_over_the_max_is_cut() {
        let home = tempfile::tempdir().unwrap();
        let bytes = vec![7u8; 600_000];
        std::fs::write(files(home.path()).join(format!("{HEX}.png")), &bytes).unwrap();
        let v = file(home.path(), &format!("{HEX}.png"), 1, 10_000_000);
        assert_eq!(decoded(&v).len() as u64, CHUNK_MAX);
        assert_eq!(v["size"], 600_000);
    }

    #[test]
    fn past_the_end_is_empty_and_ok() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(files(home.path()).join(format!("{HEX}.webp")), b"abc").unwrap();
        for from in [3, 4, u64::MAX] {
            assert_eq!(file(home.path(), &format!("{HEX}.webp"), from, 10), json!({"ok": true, "data": "", "size": 3}), "{from}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_out_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let d = files(home.path());
        let out = home.path().join("secret.png");
        std::fs::write(&out, "zqsecret").unwrap();
        std::os::unix::fs::symlink(&out, d.join(format!("{HEX}.png"))).unwrap();
        assert_eq!(file(home.path(), &format!("{HEX}.png"), 0, 10), err("usage"));
        // One that stays inside `files/` is followed.
        let other = "f".repeat(64);
        std::fs::write(d.join(format!("{other}.png")), "in").unwrap();
        std::os::unix::fs::symlink(d.join(format!("{other}.png")), d.join(format!("{HEX}.webp"))).unwrap();
        assert_eq!(decoded(&file(home.path(), &format!("{HEX}.webp"), 0, 10)), b"in");
        // `files/` itself a link elsewhere: what is in there is still the export's.
        let far = tempfile::tempdir().unwrap();
        std::fs::write(far.path().join(format!("{other}.png")), "far").unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        std::os::unix::fs::symlink(far.path(), &d).unwrap();
        assert_eq!(decoded(&file(home.path(), &format!("{other}.png"), 0, 10)), b"far");
    }
}
