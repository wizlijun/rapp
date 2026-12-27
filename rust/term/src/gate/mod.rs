//! What a command, or a question a program asks, is (exec-permission spec §4.1, §4.2), and whether what is open lets
//! it through (§4.3). Pure: what it needs of the disk comes through [`Real`].

pub mod crew;
pub mod decide;
pub mod kind;
pub mod never;
pub mod prompt;
pub mod split;
pub mod tier;
pub mod words;

use std::path::{Component, Path, PathBuf};

pub use decide::{decide, decide_line, starts_agent, Decision};
pub use kind::{classify_line, in_read_only, Verdict, BIG};
pub use never::{agy_settings_arg, agy_settings_path, allow_all, Never, DSH_ALL};
pub use prompt::classify_prompt;
pub use words::{headline, project_of, Headline, Who};

/// Where the command would run, and the places that matter.
pub struct Where<'a> {
    /// The target terminal's directory.
    pub cwd: &'a Path,
    pub home: &'a Path,
    /// rApp's data root: its `local/` is a place of secrets.
    pub data_root: &'a Path,
}

/// What a path is once its links are followed.
pub trait Real {
    /// None when that cannot be told.
    fn real(&self, p: &Path) -> Option<PathBuf>;
}

/// The disk itself: the deepest part of the path that is there is followed, the rest put back on it.
pub struct Disk;

impl Real for Disk {
    fn real(&self, p: &Path) -> Option<PathBuf> {
        let mut rest = Vec::new();
        let mut at = p.to_path_buf();
        loop {
            if let Ok(r) = at.canonicalize() {
                return Some(rest.iter().rev().fold(r, |acc, c: &std::ffi::OsString| acc.join(c)));
            }
            rest.push(at.file_name()?.to_os_string());
            at = at.parent()?.to_path_buf();
        }
    }
}

/// `word` as a path from `at.cwd`, with `.` and `..` taken out. None when it cannot be told: it has a `$`, or names
/// another user's home (`~bob`).
pub fn expand(word: &str, at: &Where) -> Option<PathBuf> {
    if word.contains('$') {
        return None;
    }
    let p = match word.strip_prefix('~') {
        Some("") => at.home.to_path_buf(),
        Some(rest) if rest.starts_with('/') => at.home.join(&rest[1..]),
        Some(_) => return None,
        None => at.cwd.join(word),
    };
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    Some(out)
}

/// Whether `p` is `dir` or under it, links followed; None when that cannot be told.
pub fn under(p: &Path, dir: &Path, fs: &dyn Real) -> Option<bool> {
    let (p, dir) = (fs.real(p)?, fs.real(dir)?);
    Some(p.starts_with(&dir))
}

#[cfg(test)]
pub(crate) mod test_fs {
    use super::*;
    use std::collections::HashMap;

    /// A disk with links of its own: a path under a link's name is under where it points.
    pub struct Links(pub HashMap<PathBuf, PathBuf>);

    impl Real for Links {
        fn real(&self, p: &Path) -> Option<PathBuf> {
            for (from, to) in &self.0 {
                if let Ok(rest) = p.strip_prefix(from) {
                    return Some(to.join(rest));
                }
            }
            Some(p.to_path_buf())
        }
    }

    pub fn none() -> Links {
        Links(HashMap::new())
    }

    pub const CWD: &str = "/w/p";

    pub fn at() -> Where<'static> {
        Where { cwd: Path::new(CWD), home: Path::new("/u"), data_root: Path::new("/u/rapp") }
    }
}
