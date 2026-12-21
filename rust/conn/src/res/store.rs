//! Where files from other devices are kept (spec §4.2, get), and how a copy gets there whole: it is written beside its
//! place as `.rapp-part` and renamed once it is complete.

use super::preview::Kind;
use std::collections::HashSet;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{Error, ErrorKind, Result, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The end of the name of a copy that is not complete.
pub const PART: &str = ".rapp-part";

/// `<data>/files/from/<device>/<src>`, with `src` as `below` has it.
pub fn local_path(data: &Path, device: &str, src: &str) -> std::result::Result<PathBuf, &'static str> {
    Ok(data.join("files").join("from").join(device).join(below(src)?))
}

/// `<data>/files/previews/<device>/<src>.<ext>`: the preview of `src`, with `src` as `below` has it.
pub fn preview_path(data: &Path, device: &str, src: &str, kind: Kind) -> std::result::Result<PathBuf, &'static str> {
    let mut name = below(src)?.into_os_string();
    name.push(".");
    name.push(kind.ext());
    Ok(data.join("files").join("previews").join(device).join(name))
}

/// The absolute path `src` as one below a directory: the leading `/` goes, `C:\a\b` (in an address `/C:/a/b`) becomes `C/a/b`.
/// `bad address`: a path with a `.` or `..` segment or a NUL, or one without a name. `bad name`: one that another device
/// may have, but that would be another copy's part here, or something else to Windows.
pub fn below(src: &str) -> std::result::Result<PathBuf, &'static str> {
    let bare = src.strip_prefix('/').unwrap_or(src);
    let drive = matches!(bare.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic());
    let bare = if drive { bare.replacen(':', "", 1).replace('\\', "/") } else { bare.to_string() };
    let segments: Vec<&str> = bare.split('/').filter(|s| !s.is_empty()).collect();
    let name = segments.last().ok_or("bad address")?;
    if segments.iter().any(|s| matches!(*s, "." | "..") || s.contains('\0')) {
        return Err("bad address");
    }
    if name.ends_with(PART) || (cfg!(windows) && !segments.iter().all(|s| whole_on_windows(s))) {
        return Err("bad name");
    }
    Ok(segments.iter().collect())
}

/// Whether Windows takes `s` as one name, as it is: it reads `\` and `:` as more than a letter, and drops a dot or blank
/// at the end.
fn whole_on_windows(s: &str) -> bool {
    !s.contains(['\\', ':']) && !s.ends_with(['.', ' '])
}

/// Where the file `name` (`safe_name`) that `device` sends here on `day` is written until it is complete: the part of this
/// path (`look`, `open_part`, `settle_new`). Its size and time are in the name, so another version has another part.
pub fn sent_path(data: &Path, device: &str, day: &str, name: &str, size: u64, mtime: u64) -> PathBuf {
    let version = if mtime == 0 { format!("{name}.{size}") } else { format!("{name}.{size}.{mtime}") };
    data.join("files").join("from").join(device).join(day).join(version)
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

/// Milliseconds since the Unix epoch.
pub(super) fn now_ms() -> u64 {
    ms(SystemTime::now())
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
    Some(Held { size: m.len(), mtime: mtime_ms(&m), at: came(path, &m) })
}

/// When the copy at `path` came (ms): `cameAt` in `gui/lib/files/came.dart` goes by the same times. The modification time is
/// the source's.
fn came(path: &Path, m: &Metadata) -> u64 {
    #[cfg(target_vendor = "apple")]
    if let Some(at) = rapp_net::added::ms(path) {
        return at;
    }
    let _ = path;
    // The rename sets this one.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (m.ctime().max(0) * 1000 + m.ctime_nsec() / 1_000_000) as u64
    }
    #[cfg(not(unix))]
    m.created().map_or(0, ms)
}

/// The copy at `dest` and its part.
pub fn look(dest: &Path) -> (Option<Held>, Option<Held>) {
    (held(dest), held(&part_of(dest)))
}

/// The copy at `dest` is not the file there, though it has its size and time: the next get must not take it for that.
pub fn doubt(dest: &Path) {
    let _ = std::fs::remove_file(part_of(dest));
    // No file has this time, unlike 0, which stands for one that is not known.
    let _ = File::options().write(true).open(dest).and_then(|f| f.set_modified(UNIX_EPOCH + Duration::from_millis(1)));
}

/// How many bytes of `part` are surely the start of the file of that size and time.
pub fn start_of(part: Option<Held>, size: u64, mtime: u64) -> u64 {
    part.filter(|p| p.mtime == mtime && p.size <= size).map_or(0, |p| p.size)
}

/// Makes sure that `dir` is there and this user's only. One that cannot be closed to others is not left behind: the
/// next try would take it for closed.
pub fn private_dir(dir: &Path) -> Result<()> {
    let new = !dir.is_dir();
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    let closed = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(dir)?.permissions()) & 0o077 == 0;
    // On Windows it goes through everything inside: once, when it is made.
    #[cfg(not(unix))]
    let closed = !new;
    if closed {
        return Ok(());
    }
    rapp_net::private::dir(dir).inspect_err(|_| {
        if new {
            let _ = std::fs::remove_dir(dir);
        }
    })
}

/// The part of `dest`, cut to its first `have` bytes and open behind them. `files/from` (or `files/previews`, for one
/// below it) is this user's only. A part that has less, or is gone, is an error: a person can clear `files/from` while the
/// other device is asked, and there would be zeros for what was there.
pub fn open_part(data: &Path, dest: &Path, have: u64) -> Result<File> {
    let files = data.join("files");
    let top = if dest.starts_with(files.join("previews")) { "previews" } else { "from" };
    private_dir(&files.join(top))?;
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().create(have == 0).truncate(false).write(true).open(part_of(dest))?;
    if f.metadata()?.len() < have {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    f.set_len(have)?;
    f.seek(SeekFrom::Start(have))?;
    Ok(f)
}

/// Ends a transfer into the part `f` of `dest`. A complete one (`end` is Ok) gets the source's time and its place. One
/// of a file that changed meanwhile goes. Any other stays, with the source's time: that is how the next one knows it
/// for the start of the same file. The name and the time vouch for the bytes, so those are on the disk first: after a
/// power loss there must be no copy that looks whole and is not.
pub fn settle(f: File, dest: &Path, mtime: u64, end: std::result::Result<(), &'static str>) -> std::result::Result<(), &'static str> {
    settle_with(File::sync_all, f, dest, mtime, end, |part| std::fs::rename(part, dest))
}

/// Held from looking for a free name until a file has it.
static NAMING: Mutex<()> = Mutex::new(());

/// `settle` for a file sent here, into the part of `at` (`sent_path`). A complete one gets the first free name that
/// `unique` makes of `name`, and never another's place: its path, links followed. `mtime` 0: none is known, and it keeps
/// the time it came.
pub fn settle_new(f: File, at: &Path, name: &str, mtime: u64, end: std::result::Result<(), &'static str>) -> std::result::Result<PathBuf, &'static str> {
    let mtime = if mtime == 0 && end.is_ok() { now_ms() } else { mtime };
    settle_with(File::sync_all, f, at, mtime, end, |part| {
        let _one = NAMING.lock().unwrap();
        let dest = at.with_file_name(super::name::unique(name, &|n| at.with_file_name(n).symlink_metadata().is_ok()));
        std::fs::rename(part, &dest)?;
        Ok(std::fs::canonicalize(&dest).unwrap_or(dest))
    })
}

/// `place` gives the complete part its name.
fn settle_with<T>(
    sync: impl Fn(&File) -> Result<()>,
    f: File,
    dest: &Path,
    mtime: u64,
    end: std::result::Result<(), &'static str>,
    place: impl FnOnce(&Path) -> Result<T>,
) -> std::result::Result<T, &'static str> {
    let (part, stamp) = (part_of(dest), UNIX_EPOCH + Duration::from_millis(mtime));
    match end {
        Ok(()) => {
            sync(&f).and_then(|()| f.set_modified(stamp)).map_err(|e| why(&e))?;
            // A rename inside the directory leaves it at when the part was begun.
            #[cfg(target_vendor = "apple")]
            rapp_net::added::set_now(&f);
            // Again behind the time, which has to be there with the name.
            sync(&f).map_err(|e| why(&e))?;
            drop(f);
            place(&part).map_err(|e| why(&e))
        }
        Err("changed") => {
            drop(f);
            let _ = std::fs::remove_file(part);
            Err("changed")
        }
        Err(e) => {
            let _ = sync(&f).and_then(|()| f.set_modified(stamp));
            Err(e)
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
        let at = |rest: &str| Ok(Path::new("/data/files/from/123456789").join(rest));
        assert_eq!(p("/tmp/a.md"), at("tmp/a.md"));
        assert_eq!(p("C:\\a\\b.md"), at("C/a/b.md"));
        assert_eq!(p("/C:/a/b.md"), at("C/a/b.md"));
        assert_eq!(p("//tmp///a b.md"), at("tmp/a b.md"));
        assert_eq!(p("/tmp/..a/b..md"), at("tmp/..a/b..md"));
        for bad in ["", "/", "//", "/a/../b", "/..", "C:\\..\\b", "/a/./b", "/a\0b", "/../a.rapp-part"] {
            assert_eq!(p(bad), Err("bad address"), "{bad:?}");
        }
        assert_eq!(p("/a.rapp-part"), Err("bad name"));
        #[cfg(not(windows))]
        assert_eq!(p("/tmp/a\\..\\b:c"), at("tmp/a\\..\\b:c"), "one name there and here");
    }

    #[test]
    fn preview_path_table() {
        let t = Path::new("/data");
        let p = |src: &str, kind| preview_path(t, "123456789", src, kind);
        assert_eq!(p("/d/a.png", Kind::Image), Ok(t.join("files/previews/123456789/d/a.png.jpg")));
        assert_eq!(p("/C:/x/v.mov", Kind::Video), Ok(t.join("files/previews/123456789/C/x/v.mov.mp4")));
        assert_eq!(p("/d/..", Kind::Image), Err("bad address"));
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

    #[test]
    fn what_is_not_on_the_disk_is_neither_whole_nor_gone_on_with() {
        let t = tempfile::tempdir().unwrap();
        let dest = local_path(t.path(), "123456789", "/d/a").unwrap();
        let stamped = || look(&dest).1.map(|p| p.mtime == 1_700_000_000_123);
        let end = |end, sync: &dyn Fn(&File) -> Result<()>| settle_with(sync, open_part(t.path(), &dest, 0).unwrap(), &dest, 1_700_000_000_123, end, |part| std::fs::rename(part, &dest));
        for (how, says) in [(Err("broken off"), "broken off"), (Ok(()), "no space")] {
            assert_eq!(end(how, &|_| Err(ErrorKind::StorageFull.into())), Err(says));
            assert_eq!((look(&dest).0, stamped()), (None, Some(false)));
            std::fs::remove_file(part_of(&dest)).unwrap();
        }
        // The bytes before the time, and both before the name.
        let seen = std::cell::RefCell::new(Vec::new());
        let sync = |_: &File| {
            seen.borrow_mut().push((look(&dest).0.is_some(), stamped()));
            Ok(())
        };
        assert_eq!(end(Err("broken off"), &sync), Err("broken off"));
        assert_eq!((seen.take(), stamped()), (vec![(false, Some(false))], Some(true)));
        std::fs::remove_file(part_of(&dest)).unwrap();
        assert_eq!(end(Ok(()), &sync), Ok(()));
        assert_eq!(seen.take(), [(false, Some(false)), (false, Some(true))]);
        assert!(look(&dest).0.is_some());
    }

    #[test]
    fn a_sent_file_gets_a_free_name() {
        let t = tempfile::tempdir().unwrap();
        let send = |text: &str, mtime| {
            let at = sent_path(t.path(), "123456789", "20261207", "a.md", text.len() as u64, mtime);
            let mut f = open_part(t.path(), &at, 0).unwrap();
            std::io::Write::write_all(&mut f, text.as_bytes()).unwrap();
            settle_new(f, &at, "a.md", mtime, Ok(())).unwrap()
        };
        let dir = std::fs::canonicalize(t.path()).unwrap().join("files/from/123456789/20261207");
        assert_eq!(send("one", 1_700_000_000_123), dir.join("a.md"));
        assert_eq!(held(&dir.join("a.md")).unwrap().mtime, 1_700_000_000_123);
        std::fs::create_dir(dir.join("a-2.md")).unwrap();
        assert_eq!(send("two", 0), dir.join("a-3.md"));
        assert!(held(&dir.join("a-3.md")).unwrap().mtime > 1_700_000_000_123);
        assert_eq!(std::fs::read(dir.join("a.md")).unwrap(), b"one");
        // Many at once, all ready before the first has its name.
        let ready: Vec<_> = (10..30)
            .map(|n| {
                let at = sent_path(t.path(), "123456789", "20261207", "b", n, 0);
                let f = open_part(t.path(), &at, 0).unwrap();
                f.set_len(n).unwrap();
                (f, at)
            })
            .collect();
        let threads: Vec<_> = ready.into_iter().map(|(f, at)| std::thread::spawn(move || settle_new(f, &at, "b", 0, Ok(())).unwrap())).collect();
        let mut sizes: Vec<u64> = threads.into_iter().map(|t| std::fs::metadata(t.join().unwrap()).unwrap().len()).collect();
        sizes.sort();
        assert_eq!(sizes, (10..30).collect::<Vec<u64>>());
    }

    /// A time between what was done and what will be: the clock of the files goes in steps.
    #[cfg(unix)]
    fn later() -> u64 {
        let step = || std::thread::sleep(Duration::from_millis(30));
        step();
        let now = now_ms();
        step();
        now
    }

    /// On Windows it came when its part was begun.
    #[cfg(unix)]
    #[test]
    fn a_copy_came_when_it_was_complete() {
        let t = tempfile::tempdir().unwrap();
        let dest = local_path(t.path(), "123456789", "/d/a").unwrap();
        let came = || look(&dest).0.unwrap().at;
        // Begun, broken off, and gone on with later.
        settle(open_part(t.path(), &dest, 0).unwrap(), &dest, 1_700_000_000_123, Err("broken off")).unwrap_err();
        let before = later();
        settle(open_part(t.path(), &dest, 0).unwrap(), &dest, 1_700_000_000_123, Ok(())).unwrap();
        let first = came();
        assert!((before..=now_ms()).contains(&first), "{before} {first}");
        // A newer version in its place.
        let f = open_part(t.path(), &dest, 0).unwrap();
        let before = later();
        settle(f, &dest, 1_700_000_000_456, Ok(())).unwrap();
        assert!((before..=now_ms()).contains(&came()), "{before} {}", came());
    }

    /// As the system does with a file it opens (`com.apple.lastuseddate#PS`).
    #[cfg(target_os = "macos")]
    #[test]
    fn a_copy_that_was_opened_is_no_newer() {
        let t = tempfile::tempdir().unwrap();
        let dest = local_path(t.path(), "123456789", "/d/a").unwrap();
        settle(open_part(t.path(), &dest, 0).unwrap(), &dest, 1_700_000_000_123, Ok(())).unwrap();
        let came = look(&dest).0;
        later();
        assert!(std::process::Command::new("/usr/bin/xattr").args(["-w", "rapp.test", "1"]).arg(&dest).status().unwrap().success());
        assert_eq!(look(&dest).0, came);
    }

    #[test]
    fn a_doubted_copy_is_got_again_from_its_start() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("a.md");
        std::fs::write(&dest, "one").unwrap();
        std::fs::write(part_of(&dest), "o").unwrap();
        doubt(&dest);
        let (copy, part) = look(&dest);
        assert_eq!((copy.map(|c| (c.size, c.mtime)), part), (Some((3, 1)), None));
        // Without a copy there is nothing to doubt, and none is made.
        doubt(&d.path().join("b.md"));
        assert!(!d.path().join("b.md").exists());
    }

    #[test]
    fn a_part_that_is_gone_is_not_gone_on_with() {
        let t = tempfile::tempdir().unwrap();
        let dest = local_path(t.path(), "123456789", "/d/a").unwrap();
        open_part(t.path(), &dest, 0).unwrap().set_len(10).unwrap();
        assert!(open_part(t.path(), &dest, 10).is_ok());
        assert!(open_part(t.path(), &dest, 11).is_err(), "nor is one that has less");
        assert_eq!(look(&dest).1.map(|p| p.size), Some(10));
        std::fs::remove_file(part_of(&dest)).unwrap();
        assert!(open_part(t.path(), &dest, 10).is_err());
        assert_eq!(look(&dest), (None, None));
    }

    #[cfg(unix)]
    #[test]
    fn what_came_from_other_devices_is_this_users_only() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let (from, dest) = (t.path().join("files/from"), local_path(t.path(), "123456789", "/d/a").unwrap());
        let mode = || std::fs::metadata(&from).unwrap().permissions().mode() & 0o777;
        open_part(t.path(), &dest, 0).unwrap();
        assert_eq!(mode(), 0o700);
        // Opened up since, or never closed.
        std::fs::set_permissions(&from, std::fs::Permissions::from_mode(0o755)).unwrap();
        open_part(t.path(), &dest, 0).unwrap();
        assert_eq!(mode(), 0o700);
        let previews = t.path().join("files/previews");
        open_part(t.path(), &preview_path(t.path(), "123456789", "/d/a.png", Kind::Image).unwrap(), 0).unwrap();
        assert_eq!(std::fs::metadata(&previews).unwrap().permissions().mode() & 0o777, 0o700);
    }
}
