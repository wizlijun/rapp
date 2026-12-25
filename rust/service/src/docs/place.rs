//! Where documents may be written (step 2 spec §4.2), and whether their repository is busy (§6.1). It only looks.

use super::watch::MAX_BYTES;
use crate::res::check::{denied, under};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Why a document is not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// rApp's own folder, or one of keys.
    Place,
    /// `ssot/` of a vault, or a `.notemd/`.
    Vault,
    /// No text, or a `.note.md`.
    Kind,
    TooBig,
    /// Git left marks of a conflict in it.
    Git,
    /// The file has another name too, and would be two files.
    Link,
    /// It is somebody else's.
    Owner,
    /// Somebody set it to be read only.
    ReadOnly,
    /// Its disk cannot do it.
    Fs,
}

impl No {
    /// The `why` of an answer.
    pub fn as_str(self) -> &'static str {
        match self {
            No::Place => "place",
            No::Vault => "vault",
            No::Kind => "kind",
            No::TooBig => "too_big",
            No::Git => "git",
            No::Link => "link",
            No::Owner => "owner",
            No::ReadOnly => "readonly",
            No::Fs => "fs",
        }
    }
}

/// What the reader shows in another way than as text (`gui/lib/view/show_copy.dart`).
const NO_TEXT: [&str; 49] = [
    "html", "htm", "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "avif", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pages", "numbers",
    "key", "rtf", "svg", "heic", "heif", "tif", "tiff", "usdz", "mp3", "m4a", "wav", "aac", "flac", "ogg", "opus", "aif", "aiff", "caf",
    "amr", "mid", "midi", "mp4", "mov", "m4v", "mkv", "webm", "avi", "3gp", "zip", "gz",
];
/// A lock of the index older than this was left behind.
const STALE_LOCK: Duration = Duration::from_secs(10 * 60);

/// The vaults of note.md `real` is in, the innermost first: each has the file `.notemd/vault-id`.
pub fn vaults(real: &Path) -> Vec<PathBuf> {
    real.ancestors().skip(1).filter(|d| d.join(".notemd/vault-id").is_file()).map(Path::to_path_buf).collect()
}

/// The `.note.md` beside `doc`; None for what has none.
pub fn companion(doc: &Path) -> Option<PathBuf> {
    let name = doc.file_name()?.to_str()?;
    let stem = name.len().checked_sub(3).filter(|n| *n > 0 && name.is_char_boundary(*n) && name[*n..].eq_ignore_ascii_case(".md"))?;
    (!is_note(doc)).then(|| doc.with_file_name(format!("{}.note.md", &name[..stem])))
}

/// The document a `.note.md` is beside; None for what is none.
pub fn doc_of(note: &Path) -> Option<PathBuf> {
    let name = note.file_name()?.to_str()?;
    let stem = name.len().checked_sub(8).filter(|n| *n > 0 && name.is_char_boundary(*n) && name[*n..].eq_ignore_ascii_case(".note.md"))?;
    Some(note.with_file_name(format!("{}.md", &name[..stem])))
}

/// Whether `p` is the name of one.
pub fn is_note(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with(".note.md"))
}

/// Whether the document at `real` (links followed) may be written, as far as its place and its file say. `home` is the
/// user's, `data` rApp's data root.
pub fn may(real: &Path, home: &Path, data: &Path) -> Result<(), No> {
    check(real, home, data, false)
}

/// [`may`]; `note`: it is the `.note.md` beside a document, written for its notes, which need not be there yet.
pub fn check(real: &Path, home: &Path, data: &Path, note: bool) -> Result<(), No> {
    if denied(real, home, data) {
        return Err(No::Place);
    }
    let notemd = |c: std::path::Component| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(".notemd");
    if real.components().any(notemd) || vaults(real).iter().any(|v| in_folder(real, &v.join("ssot"))) {
        return Err(No::Vault);
    }
    let ext = real.extension().map(|e| e.to_string_lossy().to_lowercase());
    if is_note(real) != note || ext.is_some_and(|e| NO_TEXT.contains(&e.as_str())) {
        return Err(No::Kind);
    }
    let Ok(m) = std::fs::symlink_metadata(real) else { return Ok(()) };
    if names_of(real, &m) > 1 {
        return Err(No::Link);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: it only says who runs this.
        if m.uid() != unsafe { libc::geteuid() } {
            return Err(No::Owner);
        }
    }
    if read_only(&m) {
        return Err(No::ReadOnly);
    }
    Ok(())
}

/// Whether a file of ours that is `m` was set to be read only. A swap asks for no leave to write in it, so it has to be looked at.
fn read_only(m: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "macos")]
    {
        // Locked in the Finder, or with chflags.
        let locked = libc::UF_IMMUTABLE | libc::UF_APPEND | libc::SF_IMMUTABLE | libc::SF_APPEND;
        if std::os::macos::fs::MetadataExt::st_flags(m) & locked != 0 {
            return true;
        }
    }
    #[cfg(unix)]
    return std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o200 == 0;
    #[cfg(not(unix))]
    m.permissions().readonly()
}

/// Whether `real` is in `dir`, by its path or, as a folder may have more than one, by what that folder is.
fn in_folder(real: &Path, dir: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
        if id(dir).is_some_and(|d| real.ancestors().skip(1).any(|a| id(a) == Some(d))) {
            return true;
        }
    }
    under(real, dir) || std::fs::canonicalize(dir).is_ok_and(|d| under(real, &d))
}

#[cfg(unix)]
fn names_of(_: &Path, m: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::nlink(m)
}

#[cfg(windows)]
fn names_of(p: &Path, _: &std::fs::Metadata) -> u64 {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let Ok(f) = std::fs::File::open(p) else { return 1 };
    // SAFETY: plain numbers, for which zeros will do.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the file is open until it returns, and `info` is there to be written.
    match unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } {
        0 => 1,
        _ => info.nNumberOfLinks.into(),
    }
}

/// Whether `bytes` are a document that may be written: not too much, text, and not in the middle of a merge.
pub fn content(bytes: &[u8]) -> Result<(), No> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(No::TooBig);
    }
    match std::str::from_utf8(bytes) {
        Ok(t) if t.contains('\0') => Err(No::Kind),
        Ok(t) if rapp_docs::has_conflict_marks(t) => Err(No::Git),
        Ok(_) => Ok(()),
        Err(_) => Err(No::Kind),
    }
}

/// Whether Git is at work in the repository `real` is in: what is written then may be lost, or be in its way.
pub fn repo_busy(real: &Path, now: SystemTime) -> bool {
    let Some(git) = real.ancestors().skip(1).map(|d| d.join(".git")).find(|g| g.exists()) else { return false };
    let dir = if git.is_dir() {
        git
    } else {
        // Of a work tree, or a submodule: it says where the folder is.
        let Ok(text) = std::fs::read_to_string(&git) else { return false };
        let Some(to) = text.lines().find_map(|l| l.strip_prefix("gitdir:")) else { return false };
        git.with_file_name(to.trim())
    };
    let fresh = |m: std::fs::Metadata| m.modified().is_ok_and(|t| now.duration_since(t).is_ok_and(|d| d <= STALE_LOCK) || t > now);
    std::fs::metadata(dir.join("index.lock")).is_ok_and(fresh)
        || ["MERGE_HEAD", "CHERRY_PICK_HEAD", "rebase-merge", "rebase-apply"].iter().any(|f| dir.join(f).exists())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    /// A folder, links followed, and one that stands for the user's home and the data root in it.
    fn folder() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let at = fs::canonicalize(t.path()).unwrap();
        for d in ["home/.ssh", "data/local"] {
            fs::create_dir_all(at.join(d)).unwrap();
        }
        (t, at)
    }

    fn put(root: &Path, name: &str) -> PathBuf {
        let p = root.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "x").unwrap();
        p
    }

    /// A vault as note.md makes one, with a file in each part.
    fn vault(root: &Path) {
        for f in [".notemd/vault-id", ".notemd/c.md", "ssot/a.md", "ssot/deep/a.md", "project/b.md", "project/b.note.md"] {
            put(root, f);
        }
    }

    fn asked(root: &Path, name: &str) -> Result<(), No> {
        let real = fs::canonicalize(root.join(name)).unwrap();
        may(&real, &root.join("home"), &root.join("data"))
    }

    #[test]
    fn what_is_never_written() {
        let (_t, at) = folder();
        vault(&at.join("v"));
        assert_eq!(asked(&at, "v/ssot/a.md"), Err(No::Vault));
        assert_eq!(asked(&at, "v/ssot/deep/a.md"), Err(No::Vault));
        assert_eq!(asked(&at, "v/project/b.md"), Ok(()));
        assert_eq!(asked(&at, "v/.notemd/c.md"), Err(No::Vault));
        assert_eq!(asked(&at, "v/project/b.note.md"), Err(No::Kind));
        // No vault: only the name is the same.
        put(&at, "plain/ssot/a.md");
        assert_eq!(asked(&at, "plain/ssot/a.md"), Ok(()));
        // Its folder is note.md's all the same.
        put(&at, "plain/.notemd/a.md");
        assert_eq!(asked(&at, "plain/.notemd/a.md"), Err(No::Vault));
        for f in ["home/.ssh/a.md", "data/local/a.md"] {
            put(&at, f);
            assert_eq!(asked(&at, f), Err(No::Place), "{f}");
        }
        for (f, r) in [("a.txt", Ok(())), ("README", Ok(())), ("a.rs", Ok(())), ("a.html", Err(No::Kind)), ("a.png", Err(No::Kind)), ("a.pdf", Err(No::Kind))] {
            put(&at, f);
            assert_eq!(asked(&at, f), r, "{f}");
        }
    }

    #[test]
    fn an_inner_vault_does_not_free_the_outer_one() {
        let (_t, at) = folder();
        vault(&at.join("v"));
        vault(&at.join("v/ssot/inner"));
        assert_eq!(asked(&at, "v/ssot/inner/project/b.md"), Err(No::Vault));
        let real = at.join("v/ssot/inner/project/b.md");
        assert_eq!(vaults(&real), [at.join("v/ssot/inner"), at.join("v")]);
        // And the other way round.
        vault(&at.join("v/project/inner"));
        assert_eq!(asked(&at, "v/project/inner/ssot/a.md"), Err(No::Vault));
        assert_eq!(asked(&at, "v/project/inner/project/b.md"), Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_ssot_is_ssot() {
        let (_t, at) = folder();
        vault(&at.join("v"));
        std::os::unix::fs::symlink(at.join("v/ssot"), at.join("v/project/raw")).unwrap();
        assert_eq!(asked(&at, "v/project/raw/a.md"), Err(No::Vault));
        // The other way round: `ssot` itself is a link to somewhere else.
        vault(&at.join("w"));
        fs::rename(at.join("w/ssot"), at.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(at.join("elsewhere"), at.join("w/ssot")).unwrap();
        assert_eq!(may(&at.join("w/ssot/a.md"), &at.join("home"), &at.join("data")), Err(No::Vault));
    }

    #[cfg(target_os = "macos")]
    #[allow(non_snake_case)]
    #[test]
    fn SSOT_is_ssot() {
        let (_t, at) = folder();
        vault(&at.join("v"));
        assert_eq!(may(&at.join("v/SSOT/a.md"), &at.join("home"), &at.join("data")), Err(No::Vault));
        assert_eq!(may(&at.join("v/.NoteMD/c.md"), &at.join("home"), &at.join("data")), Err(No::Vault));
        assert_eq!(may(&at.join("v/project/b.NOTE.md"), &at.join("home"), &at.join("data")), Err(No::Kind));
    }

    #[test]
    fn two_names_are_not_written() {
        let (_t, at) = folder();
        let a = put(&at, "a.md");
        assert_eq!(asked(&at, "a.md"), Ok(()));
        fs::hard_link(&a, at.join("b.md")).unwrap();
        assert_eq!(asked(&at, "a.md"), Err(No::Link));
    }

    /// Somebody wants it as it is: a swap would not even ask.
    #[test]
    fn what_is_read_only_stays_as_it_is() {
        let (_t, at) = folder();
        let a = put(&at, "a.md");
        let was = fs::metadata(&a).unwrap().permissions();
        let mut no = was.clone();
        no.set_readonly(true);
        fs::set_permissions(&a, no.clone()).unwrap();
        assert_eq!(asked(&at, "a.md"), Err(No::ReadOnly));
        fs::set_permissions(&a, was.clone()).unwrap();
        assert_eq!(asked(&at, "a.md"), Ok(()));
        // The one with its notes too.
        let n = put(&at, "a.note.md");
        fs::set_permissions(&n, no).unwrap();
        assert_eq!(check(&n, &at.join("home"), &at.join("data"), true), Err(No::ReadOnly));
        fs::set_permissions(&n, was).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Others may write in it, its owner may not.
            fs::set_permissions(&a, fs::Permissions::from_mode(0o466)).unwrap();
            assert_eq!(asked(&at, "a.md"), Err(No::ReadOnly));
        }
    }

    /// 「锁定」 in the Finder.
    #[cfg(target_os = "macos")]
    #[test]
    fn what_is_locked_stays_as_it_is() {
        let (_t, at) = folder();
        let a = put(&at, "a.md");
        let flag = |f: &str| assert!(std::process::Command::new("/usr/bin/chflags").arg(f).arg(&a).status().unwrap().success());
        flag("uchg");
        let locked = asked(&at, "a.md");
        flag("nouchg");
        assert_eq!((locked, asked(&at, "a.md")), (Err(No::ReadOnly), Ok(())));
    }

    /// The one beside a document is written for its notes, and only where the document is.
    #[test]
    fn a_companion_goes_by_the_same_places() {
        let (_t, at) = folder();
        vault(&at.join("v"));
        assert_eq!(companion(&at.join("v/project/b.md")), Some(at.join("v/project/b.note.md")));
        assert_eq!(companion(&at.join("a.markdown")), None);
        assert_eq!(companion(&at.join("b.note.md")), None);
        let ask = |f: &str| check(&at.join(f), &at.join("home"), &at.join("data"), true);
        assert_eq!(ask("v/project/b.note.md"), Ok(()));
        assert_eq!(ask("v/project/not-there-yet.note.md"), Ok(()));
        assert_eq!(ask("v/ssot/a.note.md"), Err(No::Vault));
        assert_eq!(ask("v/project/b.md"), Err(No::Kind));
    }

    #[test]
    fn what_is_in_it() {
        assert_eq!(content("\u{feff}中文\r\n".as_bytes()), Ok(()));
        assert_eq!(content(b""), Ok(()));
        assert_eq!(content(&[0xff, 0xfe, 0x41, 0]), Err(No::Kind));
        assert_eq!(content(b"a\0b"), Err(No::Kind));
        assert_eq!(content(b"<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n"), Err(No::Git));
        assert_eq!(content(&vec![b'a'; MAX_BYTES as usize + 1]), Err(No::TooBig));
    }

    #[test]
    fn a_busy_repo() {
        let (_t, at) = folder();
        let doc = put(&at, "r/docs/a.md");
        let git = at.join("r/.git");
        let now = SystemTime::now();
        assert!(!repo_busy(&doc, now), "in none");
        fs::create_dir(&git).unwrap();
        assert!(!repo_busy(&doc, now));
        let lock = put(&git, "index.lock");
        assert!(repo_busy(&doc, now));
        let old = now - Duration::from_secs(11 * 60);
        fs::File::options().write(true).open(&lock).unwrap().set_modified(old).unwrap();
        assert!(!repo_busy(&doc, now), "left behind");
        for f in ["MERGE_HEAD", "CHERRY_PICK_HEAD"] {
            let p = put(&git, f);
            assert!(repo_busy(&doc, now), "{f}");
            fs::remove_file(p).unwrap();
        }
        for d in ["rebase-merge", "rebase-apply"] {
            fs::create_dir(git.join(d)).unwrap();
            assert!(repo_busy(&doc, now), "{d}");
            fs::remove_dir(git.join(d)).unwrap();
        }
        // A work tree of it somewhere else.
        let other = put(&at, "tree/a.md");
        fs::create_dir_all(git.join("worktrees/tree")).unwrap();
        for to in [git.join("worktrees/tree").to_str().unwrap(), "../r/.git/worktrees/tree"] {
            fs::write(at.join("tree/.git"), format!("gitdir: {to}\n")).unwrap();
            assert!(!repo_busy(&other, now));
            let l = put(&git, "worktrees/tree/index.lock");
            assert!(repo_busy(&other, now), "{to}");
            assert!(!repo_busy(&doc, now), "that is the other's");
            fs::remove_file(l).unwrap();
        }
    }
}
