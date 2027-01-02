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

/// Whether `name` is the directory of one version of rApp, which a later update takes away: `0.15.3` (the headless Linux
/// package, `<root>/<version>/`) or `app-0.15.3` (Windows, `<install>\app-<version>\`). Both keep only two versions.
pub fn is_version_dir(name: &str) -> bool {
    let v = name.strip_prefix("app-").unwrap_or(name);
    v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// `exe`, a running program's own path, as one that outlives updates, for what is written down for later (a status bar's
/// command, the shell hook's program). A program in a version directory ([`is_version_dir`]) is named by
/// - `<root>/current/<name>` when `<root>/current` is a link that has it (the headless Linux package, Linux alignment
///   check #2);
/// - `<install>\bin\rapp.exe` for `<install>\app-<version>\rapp-cli.exe` (Windows: every `rapp-svc` start copies its own
///   version's `rapp-cli.exe` there, and `current` is a file, not a link).
///
/// Anything else stays as it is.
pub fn stable(exe: &Path) -> PathBuf {
    let named = || -> Option<PathBuf> {
        let dir = exe.parent()?;
        let v = dir.file_name()?.to_str()?;
        if !is_version_dir(v) {
            return None;
        }
        let (root, name) = (dir.parent()?, exe.file_name()?);
        let link = root.join("current");
        if std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()) {
            let p = link.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        let x = std::env::consts::EXE_SUFFIX;
        let cli = v.starts_with("app-") && name.to_str()? == format!("rapp-cli{x}");
        let bin = root.join("bin").join(format!("rapp{x}"));
        (cli && bin.is_file()).then_some(bin)
    };
    named().unwrap_or_else(|| exe.to_path_buf())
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

    /// WinMan 01-02: Windows runs `<install>\app-<version>\rapp-cli.exe`, keeps two versions, and every `rapp-svc` start copies
    /// its own `rapp-cli.exe` to `<install>\bin\rapp.exe`; what is written down for later names that one. Other programs of
    /// that version, and directories that are no version, stay as they are.
    #[test]
    fn a_windows_version_is_named_by_bin_rapp() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let x = std::env::consts::EXE_SUFFIX;
        let put = |p: &Path| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        };
        let cli = root.join("app-0.15.309").join(format!("rapp-cli{x}"));
        put(&cli);
        assert_eq!(stable(&cli), cli, "no bin\\rapp.exe yet");
        put(&root.join("bin").join(format!("rapp{x}")));
        assert_eq!(stable(&cli), root.join("bin").join(format!("rapp{x}")));
        let term = root.join("app-0.15.309").join(format!("rapp-term{x}"));
        put(&term);
        assert_eq!(stable(&term), term, "bin has only rapp-cli");
        for dir in ["app-next", "app-", "debug"] {
            let other = root.join(dir).join(format!("rapp-cli{x}"));
            put(&other);
            assert_eq!(stable(&other), other, "{dir} is no version directory");
        }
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
