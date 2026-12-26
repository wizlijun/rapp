//! Takes a backup stream apart into a directory (`services/center/api/backup.md`): each file written as
//! it comes, the checksum counted on the way, the end line checked. Paths may only go down.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The manifest a snapshot keeps beside its files; no file of the stream may take its name.
pub const MANIFEST: &str = "backup.json";
/// The longest line taken (a file's line, the first and the last).
const LINE_MAX: usize = 64 * 1024;

enum At {
    /// In a line (`buf` holds what came of it).
    Line,
    /// In a file's bytes.
    Body { file: fs::File, left: u64 },
    /// The newline after a file's bytes.
    Newline,
}

/// What a stream that ended well held.
#[derive(Debug, Clone, PartialEq)]
pub struct Got {
    pub head: Value,
    pub end: Value,
    pub files: u64,
    pub bytes: u64,
    /// Bytes by the first part of the path (`prefs.json`, `inputs`…).
    pub parts: BTreeMap<String, u64>,
}

pub struct Unpack {
    dir: PathBuf,
    buf: Vec<u8>,
    at: At,
    sum: Sha256,
    head: Option<Value>,
    end: Option<Value>,
    files: u64,
    bytes: u64,
    parts: BTreeMap<String, u64>,
}

/// A path as the stream may give it: relative, with `/`, no `.` or `..` part, nothing a
/// drive or a control character could hide in, not the manifest.
pub fn safe(p: &str) -> bool {
    !p.is_empty()
        && p != MANIFEST
        && !p.contains(['\\', ':'])
        && !p.chars().any(char::is_control)
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

impl Unpack {
    /// Writes into `dir` (made 0700).
    pub fn new(dir: PathBuf) -> std::io::Result<Unpack> {
        make_dir(&dir)?;
        Ok(Unpack { dir, buf: Vec::new(), at: At::Line, sum: Sha256::new(), head: None, end: None, files: 0, bytes: 0, parts: BTreeMap::new() })
    }

    /// Takes the next bytes of the stream.
    pub fn feed(&mut self, mut data: &[u8]) -> Result<(), String> {
        while !data.is_empty() {
            if self.end.is_some() {
                return Err("bytes after the end line".into());
            }
            match &mut self.at {
                At::Line => {
                    let Some(i) = data.iter().position(|b| *b == b'\n') else {
                        if self.buf.len() + data.len() > LINE_MAX {
                            return Err("a line too long".into());
                        }
                        self.buf.extend_from_slice(data);
                        return Ok(());
                    };
                    self.buf.extend_from_slice(&data[..i]);
                    data = &data[i + 1..];
                    let line = std::mem::take(&mut self.buf);
                    self.line(&line)?;
                }
                At::Body { file, left } => {
                    let n = data.len().min(usize::try_from(*left).unwrap_or(usize::MAX));
                    file.write_all(&data[..n]).map_err(|e| format!("write: {}", e.kind()))?;
                    self.sum.update(&data[..n]);
                    *left -= n as u64;
                    data = &data[n..];
                    if *left == 0 {
                        self.at = At::Newline;
                    }
                }
                At::Newline => {
                    if data[0] != b'\n' {
                        return Err("no newline after a file".into());
                    }
                    self.sum.update(b"\n");
                    data = &data[1..];
                    self.at = At::Line;
                }
            }
        }
        Ok(())
    }

    fn line(&mut self, line: &[u8]) -> Result<(), String> {
        let v: Value = serde_json::from_slice(line).map_err(|_| "a line that is not JSON".to_string())?;
        let hash = |sum: &mut Sha256| {
            sum.update(line);
            sum.update(b"\n");
        };
        if self.head.is_none() {
            if v["backup"] != 1 || v["tier"].as_str().is_none() {
                return Err("not a backup stream".into());
            }
            hash(&mut self.sum);
            self.head = Some(v);
            return Ok(());
        }
        if v["end"] == true {
            self.end = Some(v);
            return Ok(());
        }
        let (Some(path), Some(n)) = (v["path"].as_str().filter(|p| safe(p)), v["bytes"].as_u64()) else {
            return Err("a bad file line".into());
        };
        hash(&mut self.sum);
        let to = self.dir.join(path);
        if let Some(parent) = to.parent() {
            make_dir(parent).map_err(|e| format!("mkdir: {}", e.kind()))?;
        }
        let file = create(&to).map_err(|e| format!("create {path}: {}", e.kind()))?;
        self.files += 1;
        self.bytes += n;
        *self.parts.entry(path.split('/').next().unwrap_or(path).to_string()).or_default() += n;
        self.at = if n == 0 { At::Newline } else { At::Body { file, left: n } };
        Ok(())
    }

    /// The stream is over: it must have ended with its end line, whose counts and sum match.
    pub fn finish(self) -> Result<Got, String> {
        if !matches!(self.at, At::Line) || !self.buf.is_empty() {
            return Err("cut off".into());
        }
        let (Some(head), Some(end)) = (self.head, self.end) else { return Err("no end line".into()) };
        let sum = format!("{:x}", self.sum.finalize());
        if end["files"].as_u64() != Some(self.files) || end["bytes"].as_u64() != Some(self.bytes) {
            return Err("counts do not match".into());
        }
        if end["sha256"].as_str() != Some(sum.as_str()) {
            return Err("checksum does not match".into());
        }
        Ok(Got { head, end, files: self.files, bytes: self.bytes, parts: self.parts })
    }
}

/// Makes `dir` (and what leads to it) 0700.
pub fn make_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// A new file, 0600; one already there is an error (a stream that gives a path twice).
fn create(p: &Path) -> std::io::Result<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = include_bytes!("../../../../services/center/api/samples/backup-light.stream");

    fn unpack_in(chunks: &[&[u8]]) -> (tempfile::TempDir, Result<Got, String>) {
        let d = tempfile::tempdir().unwrap();
        let mut u = Unpack::new(d.path().join("snap")).unwrap();
        for c in chunks {
            if let Err(e) = u.feed(c) {
                return (d, Err(e));
            }
        }
        let r = u.finish();
        (d, r)
    }

    #[test]
    fn the_sample_comes_apart_in_any_pieces() {
        for size in [1, 7, 100, SAMPLE.len()] {
            let chunks: Vec<&[u8]> = SAMPLE.chunks(size).collect();
            let (d, got) = unpack_in(&chunks);
            let got = got.unwrap();
            assert_eq!(got.head["tier"], "light");
            assert_eq!(got.files, 6);
            assert_eq!(got.parts.keys().collect::<Vec<_>>(), ["devices.json", "prefs.json", "rules", "who"]);
            assert_eq!(got.parts.values().sum::<u64>(), got.bytes);
            let prefs: Value = serde_json::from_slice(&fs::read(d.path().join("snap/prefs.json")).unwrap()).unwrap();
            assert_eq!(prefs["docs"]["phrases"]["data"], serde_json::json!(["你好", "继续"]));
            assert!(d.path().join("snap/rules/meta.json").exists());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = |p: &str| fs::metadata(d.path().join(p)).unwrap().permissions().mode() & 0o777;
                assert_eq!((mode("snap"), mode("snap/rules"), mode("snap/prefs.json")), (0o700, 0o700, 0o600));
            }
        }
    }

    #[test]
    fn a_stream_cut_anywhere_is_refused() {
        for cut in [0, 10, SAMPLE.len() / 2, SAMPLE.len() - 1] {
            assert!(unpack_in(&[&SAMPLE[..cut]]).1.is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn a_changed_byte_is_refused() {
        let mut bad = SAMPLE.to_vec();
        let at = bad.windows(7).position(|w| w == b"MacBook").unwrap();
        bad[at] = b'N';
        assert_eq!(unpack_in(&[&bad]).1.unwrap_err(), "checksum does not match");
        let mut more = SAMPLE.to_vec();
        more.extend_from_slice(b"x");
        assert!(unpack_in(&[&more]).1.is_err());
    }

    #[test]
    fn paths_only_go_down() {
        for ok in ["prefs.json", "inputs/2026-12.ndjson", "rules/abc/1-2.json", "a..b"] {
            assert!(safe(ok), "{ok}");
        }
        for no in ["", "/etc/passwd", "../x", "a/../b", "a//b", "./a", "a\\b", "C:x", "backup.json", "a\nb"] {
            assert!(!safe(no), "{no:?}");
        }
        let head = br#"{"backup":1,"tier":"light","store":"0123456789abcdef"}"#;
        let evil = [&head[..], b"\n", br#"{"path":"../evil","bytes":1}"#, b"\nx\n"].concat();
        let (d, r) = unpack_in(&[&evil]);
        assert_eq!(r.unwrap_err(), "a bad file line");
        assert!(!d.path().join("evil").exists());
        let twice = [&head[..], b"\n", br#"{"path":"a","bytes":0}"#, b"\n\n", br#"{"path":"a","bytes":0}"#, b"\n\n"].concat();
        assert!(unpack_in(&[&twice]).1.unwrap_err().starts_with("create a"));
        assert_eq!(unpack_in(&[b"{\"x\":1}\n"]).1.unwrap_err(), "not a backup stream");
    }
}
