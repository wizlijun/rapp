//! Version directory layout, switch state (`switch.json`), step-based switch / take-over /
//! auto-rollback, and startup alignment (spec §5.1, §12.3, Plan G Tasks 4 & 5).

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rapp_update::winpkg::COMPLETE_MARK;
use serde::{Deserialize, Serialize};

use crate::install::{
    self, join_win, same_dir, uninstall_key, RegValue, System, RUN_KEY,
};
use crate::layout;
use crate::proto::Mode;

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
/// - complete `app-*` directories that are neither `own` nor `previous`, and not newer than `own`
///   (protecting a newer complete installation if an older supervisor is accidentally started).
///
/// Any other files or directories (`bin`, `current`, `switch.json`, `unins000.exe`, etc.) are never listed.
pub fn removable(
    entries: &[(String, bool)],
    own: &str,
    previous: Option<&str>,
) -> Vec<String> {
    let own_key = version_ok(own).then(|| version_key(own));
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
            if *complete && version_ok(v) {
                if let Some(ref ok) = own_key {
                    if version_key(v) > *ok {
                        continue;
                    }
                }
            }
            out.push(name.clone());
        }
    }
    out
}

/// The steps of one version switch, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    StopOld,
    Repoint { to: String },
    StartNew,
    AwaitHealthy { secs: u32 },
    Commit { previous: String },
    MarkFailed { version: String },
}

/// Returns the switch step plan. `from == None` is a fresh install.
pub fn plan(from: Option<&str>, to: &str) -> Vec<Step> {
    match from {
        None => vec![
            Step::StartNew,
            Step::AwaitHealthy { secs: 30 },
            Step::Commit {
                previous: String::new(),
            },
        ],
        Some(prev) => vec![
            Step::StopOld,
            Step::Repoint { to: to.to_string() },
            Step::StartNew,
            Step::AwaitHealthy { secs: 30 },
            Step::Commit {
                previous: prev.to_string(),
            },
        ],
    }
}

/// Returns the rollback step plan when switching to `failed` did not become healthy.
pub fn undo_plan(from: &str, failed: &str) -> Vec<Step> {
    vec![
        Step::StopOld,
        Step::Repoint {
            to: from.to_string(),
        },
        Step::StartNew,
        Step::MarkFailed {
            version: failed.to_string(),
        },
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Switched,
    WentBack { why: String },
    Stuck { why: String },
}

fn execute_step(
    sys: &mut dyn System,
    layout: &Layout,
    mode: Mode,
    active_target: &str,
    wait_pid: Option<u32>,
    step: &Step,
    healthy: &dyn Fn(Duration) -> bool,
) -> Result<(), String> {
    match step {
        Step::StopOld => match mode {
            Mode::System => sys
                .service_stop(Duration::from_secs(20))
                .map_err(|e| format!("stop old service: {e}")),
            Mode::User => {
                if let Some(pid) = wait_pid {
                    sys.stop_pid(pid, Duration::from_secs(20))
                        .map_err(|e| format!("stop old user supervisor: {e}"))
                } else {
                    Ok(())
                }
            }
        },
        Step::Repoint { to } => {
            match mode {
                Mode::System => {
                    let cmd = install::service_command(&layout.install, to);
                    sys.service_repoint(&cmd)
                        .map_err(|e| format!("repoint service to {to}: {e}"))?;
                }
                Mode::User => {
                    let cmd = install::run_command(&layout.install, to);
                    sys.reg_set(RUN_KEY, "rapp", RegValue::Sz(cmd))
                        .map_err(|e| format!("repoint Run value to {to}: {e}"))?;
                }
            }
            let _ = atomic_write(&layout.current_file(), format!("app-{to}").as_bytes());
            Ok(())
        }
        Step::StartNew => match mode {
            Mode::System => sys
                .service_start()
                .map_err(|e| format!("start service: {e}")),
            Mode::User => {
                let exe = layout::install_svc_exe(&layout.install, active_target);
                sys.start_user_supervisor(&exe)
                    .map_err(|e| format!("start user supervisor: {e}"))
            }
        },
        Step::AwaitHealthy { secs } => {
            if healthy(Duration::from_secs(u64::from(*secs))) {
                Ok(())
            } else {
                Err(format!("version {active_target} did not become healthy within {secs}s"))
            }
        }
        Step::Commit { previous } => {
            let mut st = read_switch_state(&layout.switch_file());
            st.previous = if previous.is_empty() {
                None
            } else {
                Some(previous.clone())
            };
            st.failed.retain(|v| v != active_target);
            write_switch_state(&layout.switch_file(), &st)
                .map_err(|e| format!("write switch.json: {e}"))?;
            let _ = atomic_write(
                &layout.current_file(),
                format!("app-{active_target}").as_bytes(),
            );
            Ok(())
        }
        Step::MarkFailed { version } => {
            let mut st = read_switch_state(&layout.switch_file());
            if !st.failed.iter().any(|v| v == version) {
                st.failed.push(version.clone());
            }
            write_switch_state(&layout.switch_file(), &st)
                .map_err(|e| format!("mark failed in switch.json: {e}"))
        }
    }
}

/// Executes a version switch from `from` (or `None` on fresh install) to `to`.
/// On failure when `from` is `Some`, automatically rolls back via `undo_plan` and marks `to` failed.
pub fn take_over(
    sys: &mut dyn System,
    layout: &Layout,
    mode: Mode,
    from: Option<&str>,
    to: &str,
    healthy: &dyn Fn(Duration) -> bool,
) -> Outcome {
    take_over_with_pid(sys, layout, mode, from, to, None, healthy)
}

pub fn take_over_with_pid(
    sys: &mut dyn System,
    layout: &Layout,
    mode: Mode,
    from: Option<&str>,
    to: &str,
    wait_pid: Option<u32>,
    healthy: &dyn Fn(Duration) -> bool,
) -> Outcome {
    let steps = plan(from, to);
    for step in &steps {
        if let Err(why) = execute_step(sys, layout, mode, to, wait_pid, step, healthy) {
            let Some(old) = from else {
                return Outcome::Stuck { why };
            };
            let mut rollback_errs = Vec::new();
            for ustep in undo_plan(old, to) {
                if let Err(re) = execute_step(sys, layout, mode, old, None, &ustep, healthy) {
                    rollback_errs.push(re);
                }
            }
            if rollback_errs.is_empty() {
                return Outcome::WentBack { why };
            }
            return Outcome::Stuck {
                why: format!("{why}; rollback errors: {}", rollback_errs.join("; ")),
            };
        }
    }
    Outcome::Switched
}

/// Replaces `dst` with `src`, renaming an in-use `dst` to `<name>.old-<n>` first if direct
/// replacement fails (Review Focus / Component choices).
pub fn replace_possibly_busy(src: &Path, dst: &Path) -> io::Result<()> {
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let name = dst
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rapp.exe".into());
    let tmp = parent.join(format!(".{name}.new.{}", std::process::id()));
    std::fs::copy(src, &tmp)?;
    if atomic_replace(&tmp, dst).is_ok() {
        return Ok(());
    }
    // `dst` is probably busy (executing): rename it aside in the same directory, then place new.
    let mut moved_aside = false;
    for n in 1..=100u32 {
        let aside = parent.join(format!("{name}.old-{n}"));
        if aside.exists() {
            continue;
        }
        if std::fs::rename(dst, &aside).is_ok() {
            moved_aside = true;
            break;
        }
    }
    if !moved_aside && dst.exists() {
        let _ = std::fs::remove_file(&tmp);
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "could not move busy target aside",
        ));
    }
    if let Err(e) = atomic_replace(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Run by every `rapp-svc` at startup (`service` and `user`): aligns `current`, `bin\rapp.exe`,
/// shortcut icon, firewall rule (system mode), uninstall `DisplayVersion`, and removes leftover
/// version directories and `*.old-*` binaries.
pub fn align(sys: &mut dyn System, layout: &Layout, mode: Mode, own: &str) -> Vec<String> {
    let mut changed = Vec::new();
    let want_current = format!("app-{own}");

    // 1. `current` file
    let cur_file = layout.current_file();
    let cur_now = std::fs::read_to_string(&cur_file).ok();
    let current_changed = cur_now.as_deref().map(str::trim) != Some(want_current.as_str());
    if current_changed && atomic_write(&cur_file, want_current.as_bytes()).is_ok() {
        changed.push("current".to_string());
    }

    // 2. `bin\rapp.exe` (copy from own `rapp-cli.exe` when bytes differ; rename busy aside)
    let cli_src = layout.version_dir(own).join("rapp-cli.exe");
    let bin_dst = layout.bin_rapp();
    if cli_src.is_file() {
        let same = match (std::fs::read(&cli_src), std::fs::read(&bin_dst)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same && replace_possibly_busy(&cli_src, &bin_dst).is_ok() {
            changed.push("bin/rapp.exe".to_string());
        }
    }

    // 2b. Clean up any `*.old-*` files in `bin\`
    if let Some(bin_dir) = bin_dst.parent() {
        if let Ok(rd) = std::fs::read_dir(bin_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.contains(".old-") && std::fs::remove_file(entry.path()).is_ok() {
                    changed.push(format!("removed:{name}"));
                }
            }
        }
    }

    // 3. Shortcut icon
    let all_users = mode == Mode::System;
    let icon = layout.version_dir(own).join("rapp-gui.exe");
    if (current_changed || !sys.shortcut_matches(all_users, &bin_dst, &icon))
        && sys.shortcut_set(all_users, &bin_dst, &icon).is_ok()
    {
        changed.push("shortcut".to_string());
    }

    // 4. Firewall rule (system mode)
    if mode == Mode::System {
        let svc_exe = layout.version_dir(own).join("rapp-service.exe");
        let fw_ok = sys
            .firewall_program()
            .is_some_and(|p| same_dir(&p.to_string_lossy(), &svc_exe.to_string_lossy()));
        if !fw_ok && sys.firewall_set(&svc_exe).is_ok() {
            changed.push("firewall".to_string());
        }
    }

    // 5. Uninstall DisplayVersion
    let ukey = uninstall_key(mode);
    if sys.reg_get(ukey, "DisplayVersion") != Some(RegValue::Sz(own.to_string()))
        && sys
            .reg_set(ukey, "DisplayVersion", RegValue::Sz(own.to_string()))
            .is_ok()
    {
        changed.push("uninstall-version".to_string());
    }

    // 6. Remove leftover directories (neither `own` nor `previous`, plus `.incoming-*` & incomplete)
    let sw = read_switch_state(&layout.switch_file());
    if let Ok(rd) = std::fs::read_dir(&layout.install) {
        let mut entries = Vec::new();
        for entry in rd.flatten() {
            if entry.path().is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let complete = entry.path().join(COMPLETE_MARK).is_file();
                entries.push((name, complete));
            }
        }
        for name in removable(&entries, own, sw.previous.as_deref()) {
            let p = layout.install.join(&name);
            if std::fs::remove_dir_all(&p).is_ok() {
                changed.push(format!("removed:{name}"));
            }
        }
    }

    changed
}

/// Returns the version the OS start entry currently points at (Service in system mode, Run in user mode).
pub fn start_entry_version(sys: &dyn System, mode: Mode) -> Option<String> {
    match mode {
        Mode::System => sys
            .service()
            .and_then(|s| install::version_from_command(&s.command)),
        Mode::User => match sys.reg_get(RUN_KEY, "rapp") {
            Some(RegValue::Sz(cmd)) => install::version_from_command(&cmd),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::fake::FakeSystem;

    fn make_version_on_disk(install: &Path, v: &str, cli_bytes: &[u8], complete: bool) {
        let dir = install.join(format!("app-{v}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("rapp-cli.exe"), cli_bytes).unwrap();
        std::fs::write(dir.join("rapp-gui.exe"), b"gui").unwrap();
        std::fs::write(dir.join("rapp-service.exe"), b"svc").unwrap();
        std::fs::write(dir.join("rapp-svc.exe"), b"sup").unwrap();
        if complete {
            std::fs::write(dir.join(COMPLETE_MARK), format!("{v}\n")).unwrap();
        }
    }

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
        let (l, v) =
            Layout::of_exe(Path::new(r"C:\Program Files\rapp\app-0.16.3\rapp-svc.exe")).unwrap();
        assert_eq!(l.install, PathBuf::from(r"C:\Program Files\rapp"));
        assert_eq!(v, "0.16.3");
        assert_eq!(
            l.version_dir("0.16.4"),
            PathBuf::from(r"C:\Program Files\rapp\app-0.16.4")
        );
        assert_eq!(
            l.current_file(),
            PathBuf::from(r"C:\Program Files\rapp\current")
        );
        assert_eq!(
            l.bin_rapp(),
            PathBuf::from(r"C:\Program Files\rapp\bin\rapp.exe")
        );
        assert_eq!(
            l.switch_file(),
            PathBuf::from(r"C:\Program Files\rapp\switch.json")
        );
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
    fn removable_never_deletes_newer_complete_version() {
        let entries = vec![
            ("app-0.15.73".to_string(), true),
            ("app-0.15.74".to_string(), true),
            ("app-0.15.80".to_string(), true),
            ("app-0.15.81".to_string(), false),
        ];
        let got = removable(&entries, "0.15.74", None);
        assert_eq!(got, vec!["app-0.15.73", "app-0.15.81"]);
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
        std::fs::write(
            &f,
            r#"{"previous":"0.15.1","failed":["0.15.9"],"future_key":123}"#,
        )
        .unwrap();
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

    #[test]
    fn plan_for_fresh_install_and_for_upgrade() {
        assert_eq!(
            plan(None, "1.0.0"),
            vec![
                Step::StartNew,
                Step::AwaitHealthy { secs: 30 },
                Step::Commit {
                    previous: String::new()
                },
            ]
        );
        assert_eq!(
            plan(Some("1.0.0"), "1.1.0"),
            vec![
                Step::StopOld,
                Step::Repoint { to: "1.1.0".into() },
                Step::StartNew,
                Step::AwaitHealthy { secs: 30 },
                Step::Commit {
                    previous: "1.0.0".into()
                },
            ]
        );
    }

    #[test]
    fn healthy_switch_commits_previous() {
        let d = tempfile::tempdir().unwrap();
        let layout = Layout::new(d.path().to_path_buf());
        let mut sys = FakeSystem::new();
        sys.service_create(&install::service_command(d.path(), "1.0.0"))
            .unwrap();
        sys.service_start().unwrap();

        let out = take_over(&mut sys, &layout, Mode::System, Some("1.0.0"), "1.1.0", &|_| true);
        assert_eq!(out, Outcome::Switched);
        assert_eq!(start_entry_version(&sys, Mode::System).as_deref(), Some("1.1.0"));
        assert!(sys.service().unwrap().running);
        let sw = read_switch_state(&layout.switch_file());
        assert_eq!(sw.previous.as_deref(), Some("1.0.0"));
        assert!(sw.failed.is_empty());
        assert_eq!(std::fs::read_to_string(layout.current_file()).unwrap(), "app-1.1.0");
    }

    #[test]
    fn unhealthy_switch_goes_back_and_marks_failed() {
        let d = tempfile::tempdir().unwrap();
        let layout = Layout::new(d.path().to_path_buf());
        let mut sys = FakeSystem::new();
        sys.service_create(&install::service_command(d.path(), "1.0.0"))
            .unwrap();
        sys.service_start().unwrap();

        let out = take_over(
            &mut sys,
            &layout,
            Mode::System,
            Some("1.0.0"),
            "1.1.0",
            &|_| false,
        );
        assert!(matches!(out, Outcome::WentBack { .. }));
        assert_eq!(start_entry_version(&sys, Mode::System).as_deref(), Some("1.0.0"));
        assert!(sys.service().unwrap().running);
        let sw = read_switch_state(&layout.switch_file());
        assert_eq!(sw.failed, vec!["1.1.0"]);
    }

    #[test]
    fn going_back_failing_reports_stuck_and_points_at_from() {
        let d = tempfile::tempdir().unwrap();
        let layout = Layout::new(d.path().to_path_buf());
        let mut sys = FakeSystem::new();
        sys.service_create(&install::service_command(d.path(), "1.0.0"))
            .unwrap();
        sys.fail_on_service_start = true;

        let out = take_over(&mut sys, &layout, Mode::System, Some("1.0.0"), "1.1.0", &|_| true);
        assert!(matches!(out, Outcome::Stuck { .. }));
        assert_eq!(start_entry_version(&sys, Mode::System).as_deref(), Some("1.0.0"));
        assert_eq!(read_switch_state(&layout.switch_file()).failed, vec!["1.1.0"]);
    }

    #[test]
    fn interrupted_at_every_step() {
        // Review Focus 1: cut off after every prefix of the step list, then boot whichever
        // version the start entry points at and run `align`. Everything agrees with that version.
        let full_steps = plan(Some("1.0.0"), "2.0.0");
        for prefix_len in 0..=full_steps.len() {
            let d = tempfile::tempdir().unwrap();
            let layout = Layout::new(d.path().to_path_buf());
            make_version_on_disk(d.path(), "0.9.0", b"cli-0.9", true);
            make_version_on_disk(d.path(), "1.0.0", b"cli-1.0", true);

            let mut sys = FakeSystem::new();
            sys.service_create(&install::service_command(d.path(), "1.0.0"))
                .unwrap();
            sys.service_start().unwrap();
            align(&mut sys, &layout, Mode::System, "1.0.0");

            // Now an upgrade unpacks 2.0.0 (plus simulate stale incomplete leftovers before switch).
            make_version_on_disk(d.path(), "0.9.0", b"cli-0.9", true);
            make_version_on_disk(d.path(), "2.0.0", b"cli-2.0", true);
            make_version_on_disk(d.path(), "3.0.0", b"cli-3.0", false);
            std::fs::create_dir_all(d.path().join(".incoming-9.9.9")).unwrap();

            for step in &full_steps[..prefix_len] {
                execute_step(&mut sys, &layout, Mode::System, "2.0.0", None, step, &|_| true)
                    .unwrap();
            }

            // Simulate power-cut reboot: start whichever version the start entry points at.
            let booted = start_entry_version(&sys, Mode::System).unwrap();
            assert!(booted == "1.0.0" || booted == "2.0.0");
            align(&mut sys, &layout, Mode::System, &booted);

            // Check everything agrees with `booted`.
            assert_eq!(
                std::fs::read_to_string(layout.current_file()).unwrap(),
                format!("app-{booted}")
            );
            let want_cli = if booted == "1.0.0" { b"cli-1.0" } else { b"cli-2.0" };
            assert_eq!(std::fs::read(layout.bin_rapp()).unwrap(), want_cli);
            let want_fw = layout.version_dir(&booted).join("rapp-service.exe");
            assert_eq!(sys.firewall_program(), Some(want_fw));
            let want_icon = layout.version_dir(&booted).join("rapp-gui.exe");
            assert!(sys.shortcut_matches(true, &layout.bin_rapp(), &want_icon));
            assert_eq!(
                sys.reg_get(uninstall_key(Mode::System), "DisplayVersion"),
                Some(RegValue::Sz(booted.clone()))
            );
            // Incomplete app-3.0.0 and .incoming-9.9.9 must be gone!
            assert!(!d.path().join("app-3.0.0").exists());
            assert!(!d.path().join(".incoming-9.9.9").exists());
            // Old app-0.9.0 must be gone (neither own nor previous).
            assert!(!d.path().join("app-0.9.0").exists());
        }
    }

    #[test]
    fn align_twice_changes_nothing_the_second_time() {
        let d = tempfile::tempdir().unwrap();
        let layout = Layout::new(d.path().to_path_buf());
        make_version_on_disk(d.path(), "1.0.0", b"cli-1.0", true);
        let mut sys = FakeSystem::new();

        let first = align(&mut sys, &layout, Mode::System, "1.0.0");
        assert!(!first.is_empty());
        let second = align(&mut sys, &layout, Mode::System, "1.0.0");
        assert!(second.is_empty(), "expected no changes on second align, got {second:?}");
    }

    #[test]
    fn align_renames_a_busy_bin_away() {
        let d = tempfile::tempdir().unwrap();
        let layout = Layout::new(d.path().to_path_buf());
        make_version_on_disk(d.path(), "1.0.0", b"cli-v1", true);
        make_version_on_disk(d.path(), "2.0.0", b"cli-v2", true);
        let bin_dir = d.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let bin = layout.bin_rapp();
        std::fs::write(&bin, b"cli-v1").unwrap();

        // Hold an open file handle to `bin\rapp.exe` (on Windows without delete-sharing, or test
        // direct replace + old cleanup).
        #[cfg(windows)]
        let _lock = {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_SHARE_READ (1): denies overwrite/delete while permitting same-dir rename.
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(1 | 4) // FILE_SHARE_READ | FILE_SHARE_DELETE (rename needs DELETE)
                .open(&bin)
                .unwrap()
        };

        let mut sys = FakeSystem::new();
        align(&mut sys, &layout, Mode::User, "2.0.0");
        assert_eq!(std::fs::read(&bin).unwrap(), b"cli-v2");

        #[cfg(windows)]
        {
            drop(_lock);
            // Next align cleans up any `.old-*` file left behind.
            align(&mut sys, &layout, Mode::User, "2.0.0");
            let leftovers: Vec<_> = std::fs::read_dir(&bin_dir)
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().contains(".old-"))
                .collect();
            assert!(leftovers.is_empty(), "old files should be cleaned up: {leftovers:?}");
        }
    }
}
