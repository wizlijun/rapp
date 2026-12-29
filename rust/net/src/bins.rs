//! Locating worker binaries: `RAPP_BIN_DIR` → own dir → `PATH` (spec §3).

use std::path::{Path, PathBuf};

pub fn bin_dir_from_env() -> Option<PathBuf> {
    std::env::var_os("RAPP_BIN_DIR").map(PathBuf::from)
}

pub fn find(name: &str, bin_dir: Option<&Path>) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let own = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    #[cfg(not(windows))]
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    // Sibling programs are found by full path only, never through `PATH` (spec §8.2 rule 3).
    #[cfg(windows)]
    let path: Vec<PathBuf> = Vec::new();
    bin_dir
        .map(Path::to_path_buf)
        .into_iter()
        .chain(own)
        .chain::<Vec<PathBuf>>(path)
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

/// `exe`, a running program's own path, as one that outlives updates (Linux alignment check #2): the headless Linux
/// package runs `<root>/<version>/<name>` and keeps only two versions, so what is written down for later (a status
/// bar's command, the shell hook's program) names `<root>/current/<name>` when `<root>/current` is a link that has it.
/// Anything else stays as it is.
pub fn stable(exe: &Path) -> PathBuf {
    let current = || -> Option<PathBuf> {
        let dir = exe.parent()?;
        let v = dir.file_name()?.to_str()?;
        let versioned = v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || c == '.');
        let link = dir.parent()?.join("current");
        let is_link = std::fs::symlink_metadata(&link).ok()?.file_type().is_symlink();
        let p = link.join(exe.file_name()?);
        (versioned && is_link && p.is_file()).then_some(p)
    };
    current().unwrap_or_else(|| exe.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linux alignment check #2: the headless package runs `<root>/<version>/<name>` and keeps two versions, so what is
    /// written down for later names `<root>/current/<name>`; anything else stays as it is.
    #[cfg(unix)]
    #[test]
    fn a_versioned_program_is_named_by_its_current_link() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        std::fs::create_dir_all(root.join("0.15.3")).unwrap();
        std::fs::write(root.join("0.15.3/rapp-cli"), "").unwrap();
        let exe = root.join("0.15.3/rapp-cli");
        assert_eq!(stable(&exe), exe, "no current link yet");
        std::os::unix::fs::symlink("0.15.3", root.join("current")).unwrap();
        assert_eq!(stable(&exe), root.join("current/rapp-cli"));
        assert_eq!(stable(&root.join("0.15.3/rapp-term")), root.join("0.15.3/rapp-term"), "not in current");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/rapp-cli"), "").unwrap();
        assert_eq!(stable(&root.join("bin/rapp-cli")), root.join("bin/rapp-cli"), "not a version directory");
        let app = Path::new("/Applications/rapp.app/Contents/MacOS/rapp-cli");
        assert_eq!(stable(app), app);
    }

    #[test]
    fn bin_dir_wins_then_path() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join(format!("rapp-zz-test{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&fake, "").unwrap();
        assert_eq!(find("rapp-zz-test", Some(dir.path())), Some(fake));
        assert_eq!(find("rapp-zz-missing", Some(dir.path())), None);
        // `sh` lives on PATH on every unix box.
        #[cfg(unix)]
        assert!(find("sh", Some(dir.path())).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn never_looks_in_path() {
        // cmd.exe is on every PATH.
        assert!(find("cmd", None).is_none());
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("张 三");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("x.exe"), "").unwrap();
        assert_eq!(find("x", Some(&dir)), Some(dir.join("x.exe")));
    }
}
