//! Where files from other devices are kept (spec §4.2, get), and how a copy gets there whole: it is written beside its
//! place as `.rapp-part` and renamed once it is complete.

use std::collections::HashSet;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{Error, ErrorKind, Result, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The end of the name of a copy that is not complete.
pub const PART: &str = ".rapp-part";

/// `<data>/files/from/<device>/<src>`: the leading `/` goes, `C:\a\b` (in an address `/C:/a/b`) becomes `C/a/b`. None for
/// a path with a `.` or `..` segment or a NUL, one without a name, and a name that is another copy's part.
pub fn local_path(data: &Path, device: &str, src: &str) -> Option<PathBuf> {
    let bare = src.strip_prefix('/').unwrap_or(src);
    let drive = matches!(bare.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic());
    let bare = if drive { bare.replacen(':', "", 1).replace('\\', "/") } else { bare.to_string() };
    let segments: Vec<&str> = bare.split('/').filter(|s| !s.is_empty()).collect();
    if segments.last()?.ends_with(PART) || segments.iter().any(|s| matches!(*s, "." | "..") || s.contains('\0') || (cfg!(windows) && !whole_on_windows(s))) {
        return None;
    }
    Some(data.join("files").join("from").join(device).join(segments.iter().collect::<PathBuf>()))
}

/// Whether Windows takes `s` as one name, as it is: it reads `\` and `:` as more than a letter, and drops a dot or blank
/// at the end.
fn whole_on_windows(s: &str) -> bool {
    !s.contains(['\\', ':']) && !s.ends_with(['.', ' '])
}

fn part_of(dest: &Path) -> PathBuf {
    let mut p = dest.as_os_str().to_os_string();
    p.push(PART);
    p.into()
}

/// The modification time in ms, as it goes over the wire and as copies are compared by.
pub fn mtime_ms(m: &Metadata) -> u64 {
    m.modified().map_or(0, ms)
}

fn ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A copy, or the part of one, as it is on the disk.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Held {
    pub size: u64,
    /// The source's, once the copy is complete or its transfer has ended early.
    pub mtime: u64,
    /// When it was put there (ms).
    pub at: u64,
}

fn held(path: &Path) -> Option<Held> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    // The modification time is the source's; the rename sets this one.
    #[cfg(unix)]
    let at = {
        use std::os::unix::fs::MetadataExt;
        (m.ctime().max(0) * 1000 + m.ctime_nsec() / 1_000_000) as u64
    };
    #[cfg(not(unix))]
    let at = m.created().map_or(0, ms);
    Some(Held { size: m.len(), mtime: mtime_ms(&m), at })
}

/// The copy at `dest` and its part.
pub fn look(dest: &Path) -> (Option<Held>, Option<Held>) {
    (held(dest), held(&part_of(dest)))
}

/// The part of `dest`, cut to its first `have` bytes and open behind them. `files/from` is this user's only.
pub fn open_part(data: &Path, dest: &Path, have: u64) -> Result<File> {
    let from = data.join("files").join("from");
    if !from.is_dir() {
        std::fs::create_dir_all(&from)?;
        rapp_net::private::dir(&from)?;
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().create(true).truncate(false).write(true).open(part_of(dest))?;
    f.set_len(have)?;
    f.seek(SeekFrom::Start(have))?;
    Ok(f)
}

/// Ends a transfer into the part `f` of `dest`. A complete one (`end` is Ok) gets the source's time and its place. One
/// of a file that changed meanwhile goes. Any other stays, with the source's time: that is how the next one knows it
/// for the start of the same file.
pub fn settle(f: File, dest: &Path, mtime: u64, end: std::result::Result<(), &'static str>) -> std::result::Result<(), &'static str> {
    let (part, stamp) = (part_of(dest), UNIX_EPOCH + Duration::from_millis(mtime));
    match end {
        Ok(()) => {
            f.set_modified(stamp).map_err(|e| why(&e))?;
            drop(f);
            std::fs::rename(part, dest).map_err(|e| why(&e))
        }
        Err("changed") => {
            drop(f);
            let _ = std::fs::remove_file(part);
            end
        }
        Err(_) => {
            let _ = f.set_modified(stamp);
            end
        }
    }
}

/// A failure to write here, as the reply says it.
pub fn why(e: &Error) -> &'static str {
    match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "no space",
        _ => "cannot write",
    }
}

/// The places being written now, in lower case: `A.md` and `a.md` are one file on a Mac or Windows.
static BUSY: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// The right to write one place, given back when dropped.
pub struct Claim(String);

impl Claim {
    /// None while another has it.
    pub fn take(dest: &Path) -> Option<Claim> {
        let place = dest.to_string_lossy().to_lowercase();
        BUSY.lock().unwrap().get_or_insert_default().insert(place.clone()).then(|| Claim(place))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(b) = BUSY.lock().unwrap().as_mut() {
            b.remove(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_path_table() {
        let p = |src: &str| local_path(Path::new("/data"), "123456789", src);
        let at = |rest: &str| Some(Path::new("/data/files/from/123456789").join(rest));
        assert_eq!(p("/tmp/a.md"), at("tmp/a.md"));
        assert_eq!(p("C:\\a\\b.md"), at("C/a/b.md"));
        assert_eq!(p("/C:/a/b.md"), at("C/a/b.md"));
        assert_eq!(p("//tmp///a b.md"), at("tmp/a b.md"));
        assert_eq!(p("/tmp/..a/b..md"), at("tmp/..a/b..md"));
        for bad in ["", "/", "//", "/a/../b", "/..", "C:\\..\\b", "/a/./b", "/a\0b", "/a.rapp-part"] {
            assert_eq!(p(bad), None, "{bad:?}");
        }
        #[cfg(not(windows))]
        assert_eq!(p("/tmp/a\\..\\b:c"), at("tmp/a\\..\\b:c"), "one name there and here");
    }

    #[test]
    fn names_windows_would_read_as_something_else() {
        for bad in ["a\\..\\b", "a:b", "..\\b", "a.", ".. ", "C:"] {
            assert!(!whole_on_windows(bad), "{bad}");
        }
        assert!(whole_on_windows("a b.tar.gz"));
    }

    #[test]
    fn a_place_is_written_by_one_at_a_time() {
        let (a, b) = (Path::new("/claim/a"), Path::new("/claim/b"));
        let first = Claim::take(a);
        assert!(first.is_some() && Claim::take(a).is_none() && Claim::take(Path::new("/claim/A")).is_none() && Claim::take(b).is_some());
        drop(first);
        assert!(Claim::take(a).is_some());
    }

    #[test]
    fn a_full_disk_is_told_from_the_rest() {
        assert_eq!(why(&ErrorKind::StorageFull.into()), "no space");
        assert_eq!(why(&ErrorKind::QuotaExceeded.into()), "no space");
        assert_eq!(why(&ErrorKind::PermissionDenied.into()), "cannot write");
    }

    #[test]
    fn how_a_transfer_ends() {
        let t = tempfile::tempdir().unwrap();
        let dest = local_path(t.path(), "123456789", "/d/a").unwrap();
        let end = |end| settle(open_part(t.path(), &dest, 0).unwrap(), &dest, 1_700_000_000_123, end);
        assert_eq!(end(Err("no space")), Err("no space"));
        let (copy, part) = look(&dest);
        assert_eq!((copy, part.map(|p| (p.size, p.mtime))), (None, Some((0, 1_700_000_000_123))));
        assert_eq!(end(Err("changed")), Err("changed"));
        assert_eq!(look(&dest), (None, None));
        assert_eq!(end(Ok(())), Ok(()));
        let (copy, part) = look(&dest);
        assert_eq!((copy.map(|p| (p.size, p.mtime)), part), (Some((0, 1_700_000_000_123)), None));
        assert!(copy.unwrap().at > 1_700_000_000_123, "when it came, not the source's time");
        // A directory where the file should go: the part stays, with the time, for the next try.
        std::fs::remove_file(&dest).unwrap();
        std::fs::create_dir(&dest).unwrap();
        assert_eq!(end(Ok(())), Err("cannot write"));
        assert_eq!(look(&dest).1.map(|p| p.mtime), Some(1_700_000_000_123));
    }
}
