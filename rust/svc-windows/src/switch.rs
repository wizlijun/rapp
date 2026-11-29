//! Version directory layout, switch state (`switch.json`), and removable-directory rules
//! (spec §5.1, §12.3, Plan G Tasks 4 & 5).

use std::io;
use std::path::{Path, PathBuf};

use rapp_update::winpkg::COMPLETE_MARK;
use serde::{Deserialize, Serialize};

use crate::install::join_win;
use crate::layout;

/// Strict version check for upgrade requests: 1 to 4 dot-separated groups of 1 to 6 ASCII digits,
/// nothing else (no `v`, no whitespace, no path separators, no suffixes).
pub fn version_ok(v: &str) -> bool {
    if v.is_empty() {
        return false;
    }
    let mut groups = 0usize;
    for g in v.split('.') {
        if g.is_empty() || g.len() > 6 || !g.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        groups += 1;
    }
    (1..=4).contains(&groups)
}

fn version_key(v: &str) -> Vec<u64> {
    v.split('.')
        .map(|g| g.parse::<u64>().unwrap_or(0))
        .collect()
}

/// On-disk layout of an installed rApp root (`C:\Program Files\rapp` or `%LOCALAPPDATA%\Programs\rapp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub install: PathBuf,
}

impl Layout {
    pub fn new(install: PathBuf) -> Self {
        Self { install }
    }

    pub fn version_dir(&self, v: &str) -> PathBuf {
        join_win(&self.install, &format!("app-{v}"))
    }

    pub fn current_file(&self) -> PathBuf {
        join_win(&self.install, "current")
    }

    pub fn bin_rapp(&self) -> PathBuf {
        join_win(&join_win(&self.install, "bin"), "rapp.exe")
    }

    pub fn switch_file(&self) -> PathBuf {
        join_win(&self.install, "switch.json")
    }

    /// Infers `(Layout, own_version)` when `exe` lives at `<install>\app-<version>\<name>.exe`.
    pub fn of_exe(exe: &Path) -> Option<(Layout, String)> {
        let ver_dir = layout::version_dir_of(exe)?;
        let dir_str = ver_dir.to_string_lossy();
        let leaf = dir_str
            .rsplit(['\\', '/'])
            .next()
            .filter(|s| !s.is_empty())?;
        let version = leaf.strip_prefix("app-")?;
        if !version_ok(version) {
            return None;
        }
        let install = layout::version_dir_of(&ver_dir)?;
        Some((Layout { install }, version.to_string()))
    }
}

/// Returns all complete versions under `install` (having `COMPLETE_MARK`), sorted oldest -> newest.
pub fn complete_versions(install: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(install) else {
        return Vec::new();
    };
    let mut versions = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(v) = name.strip_prefix("app-") {
            if version_ok(v) && entry.path().join(COMPLETE_MARK).is_file() {
                versions.push(v.to_string());
            }
        }
    }
    versions.sort_by(|a, b| version_key(a).cmp(&version_key(b)).then_with(|| a.cmp(b)));
    versions
}

/// Persisted switch metadata in `<install>\switch.json`, written only by `rapp-svc`.
#[derive(Serialize, Deserialize, Default, PartialEq, Eq, Debug, Clone)]
#[serde(default)]
pub struct SwitchState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    #[serde(default)]
    pub failed: Vec<String>,
}

/// Reads `<install>\switch.json`; missing or corrupt files return `SwitchState::default()`.
pub fn read_switch_state(path: &Path) -> SwitchState {
    let Ok(bytes) = std::fs::read(path) else {
        return SwitchState::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Atomically writes `bytes` to `target` via a same-directory temp file + `sync_all` + atomic replace.
pub fn atomic_write(target: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tmp".into());
    let tmp = parent.join(format!(".{name}.tmp.{}", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = atomic_replace(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(windows)]
fn atomic_replace(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let from_w: Vec<u16> = from.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let to_w: Vec<u16> = to.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: both pointers are NUL-terminated UTF-16 paths in the same directory.
    let ok = unsafe {
        MoveFileExW(
            from_w.as_ptr(),
            to_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn atomic_replace(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)
}

pub fn write_switch_state(path: &Path, state: &SwitchState) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(path, &bytes)
}

/// Directories to delete under `<install>`:
/// - `.incoming-*` staging leftovers,
/// - incomplete `app-*` directories (not `own`),
/// - complete `app-*` directories that are neither `own` nor `previous`.
///
/// Any other files or directories (`bin`, `current`, `switch.json`, `unins000.exe`, etc.) are never listed.
pub fn removable(
    entries: &[(String, bool)],
    own: &str,
    previous: Option<&str>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (name, complete) in entries {
        if name.starts_with(".incoming-") {
            out.push(name.clone());
            continue;
        }
        if let Some(v) = name.strip_prefix("app-") {
            if v == own {
                continue;
            }
            if *complete && previous == Some(v) {
                continue;
            }
            out.push(name.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ok_table() {
        for good in ["0.16.3", "1", "1.2", "1.2.3.4", "123456.0.1"] {
            assert!(version_ok(good), "expected valid: {good:?}");
        }
        for bad in [
            "",
            r"1.0.0\..\x",
            "1.0.0 ",
            " 1.0.0",
            "v1.0.0",
            "1..2",
            "1.2.3.4.5",
            "1234567",
            "0000000000000000000000000000000000000000",
            "1.0.0-beta",
            "../1.0.0",
            "1.0/2",
        ] {
            assert!(!version_ok(bad), "expected invalid: {bad:?}");
        }
    }

    #[test]
    fn layout_of_exe_parses_windows_path() {
        let (l, v) = Layout::of_exe(Path::new(r"C:\Program Files\rapp\app-0.16.3\rapp-svc.exe")).unwrap();
        assert_eq!(l.install, PathBuf::from(r"C:\Program Files\rapp"));
        assert_eq!(v, "0.16.3");
        assert_eq!(l.version_dir("0.16.4"), PathBuf::from(r"C:\Program Files\rapp\app-0.16.4"));
        assert_eq!(l.current_file(), PathBuf::from(r"C:\Program Files\rapp\current"));
        assert_eq!(l.bin_rapp(), PathBuf::from(r"C:\Program Files\rapp\bin\rapp.exe"));
        assert_eq!(l.switch_file(), PathBuf::from(r"C:\Program Files\rapp\switch.json"));
        assert!(Layout::of_exe(Path::new(r"C:\tmp\rapp-svc.exe")).is_none());
    }

    #[test]
    fn removable_table() {
        let entries = vec![
            ("app-0.15.0".to_string(), true),
            ("app-0.15.1".to_string(), true),
            ("app-0.15.2".to_string(), true),
            ("app-9.9.9".to_string(), false),
            (".incoming-1.0.0".to_string(), false),
            ("bin".to_string(), false),
            ("current".to_string(), false),
            ("switch.json".to_string(), false),
            ("unins000.exe".to_string(), false),
            ("other-dir".to_string(), true),
        ];
        let got = removable(&entries, "0.15.2", Some("0.15.1"));
        assert_eq!(got, vec!["app-0.15.0", "app-9.9.9", ".incoming-1.0.0"]);
    }

    #[test]
    fn switch_state_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("switch.json");
        let st = SwitchState {
            previous: Some("0.15.73".into()),
            failed: vec!["0.15.75".into()],
        };
        write_switch_state(&f, &st).unwrap();
        assert_eq!(read_switch_state(&f), st);
    }

    #[test]
    fn unknown_keys_are_kept_out_without_error() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("switch.json");
        std::fs::write(&f, r#"{"previous":"0.15.1","failed":["0.15.9"],"future_key":123}"#).unwrap();
        let st = read_switch_state(&f);
        assert_eq!(
            st,
            SwitchState {
                previous: Some("0.15.1".into()),
                failed: vec!["0.15.9".into()],
            }
        );
        write_switch_state(&f, &st).unwrap();
        let raw = std::fs::read_to_string(&f).unwrap();
        assert!(!raw.contains("future_key"));
    }

    #[test]
    fn complete_versions_sorted_oldest_to_newest() {
        let d = tempfile::tempdir().unwrap();
        for (name, complete) in [
            ("app-0.10.0", true),
            ("app-0.2.0", true),
            ("app-0.9.5", true),
            ("app-0.11.0", false),
            (".incoming-0.12.0", true),
        ] {
            let p = d.path().join(name);
            std::fs::create_dir_all(&p).unwrap();
            if complete {
                std::fs::write(p.join(COMPLETE_MARK), "ok").unwrap();
            }
        }
        assert_eq!(complete_versions(d.path()), vec!["0.2.0", "0.9.5", "0.10.0"]);
    }
}
