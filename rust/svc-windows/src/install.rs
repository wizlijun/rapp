//! All system changes made by installing rApp on Windows (spec §12.2) and their exact inverse.
//! Pure logic over the `System` trait so every scenario tests on macOS, Linux, and Windows.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::proto::Mode;
use crate::settings;

/// Inno Setup AppId used in `installer/windows/rapp.iss` so `rapp-svc` can keep `DisplayVersion`
/// current across online upgrades.
pub const INNO_APP_ID: &str = "{A9C5F7D2-8B1E-4E6A-9D3C-7F2E1A8B4C6D}_is1";

pub const SETTINGS_KEY: &str = r"HKLM\Software\rapp";
pub const USER_SETTINGS_KEY: &str = r"HKCU\Software\rapp";
pub const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
pub const SYSTEM_ENV_KEY: &str =
    r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
pub const USER_ENV_KEY: &str = r"HKCU\Environment";
pub const SAS_POLICY_KEY: &str =
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
pub const SAS_POLICY_VAL: &str = "SoftwareSASGeneration";
pub const SYSTEM_UNINSTALL_KEY: &str =
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A9C5F7D2-8B1E-4E6A-9D3C-7F2E1A8B4C6D}_is1";
pub const USER_UNINSTALL_KEY: &str =
    r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A9C5F7D2-8B1E-4E6A-9D3C-7F2E1A8B4C6D}_is1";

pub const ERR_SYSTEM_ALREADY_INSTALLED: &str =
    "这台电脑已经装了带系统服务的 rApp，请先卸载它";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    InstallDir,
    Service,
    RunValue,
    Settings,
    Path,
    Shortcut,
    UninstallVersion,
    Firewall,
    SasPolicy,
    DataDirs,
}

impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Item::InstallDir => "install-dir",
            Item::Service => "service",
            Item::RunValue => "run-value",
            Item::Settings => "settings",
            Item::Path => "path",
            Item::Shortcut => "shortcut",
            Item::UninstallVersion => "uninstall-version",
            Item::Firewall => "firewall",
            Item::SasPolicy => "sas-policy",
            Item::DataDirs => "data-dirs",
        }
    }
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

const SYSTEM_ITEMS: [Item; 9] = [
    Item::InstallDir,
    Item::Settings,
    Item::Service,
    Item::Firewall,
    Item::SasPolicy,
    Item::Path,
    Item::Shortcut,
    Item::UninstallVersion,
    Item::DataDirs,
];

const USER_ITEMS: [Item; 6] = [
    Item::InstallDir,
    Item::RunValue,
    Item::Path,
    Item::Shortcut,
    Item::UninstallVersion,
    Item::DataDirs,
];

pub fn items(mode: Mode) -> &'static [Item] {
    match mode {
        Mode::System => &SYSTEM_ITEMS,
        Mode::User => &USER_ITEMS,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub mode: Mode,
    pub install: PathBuf,
    pub version: String,
    /// Owner SID for silent installs; `None` opens a 10-minute claim window when no owner is set.
    pub owner: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegValue {
    Sz(String),
    ExpandSz(String),
    Dword(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceInfo {
    pub command: String,
    pub auto_start: bool,
    pub running: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningTerminal {
    pub pid: u32,
    pub user: String,
    pub title: String,
}

#[derive(Debug)]
pub enum InstallError {
    OtherModeExists(String),
    InvalidOwner(String),
    Failed { item: Item, source: io::Error },
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstallError::OtherModeExists(s) => write!(f, "{s}"),
            InstallError::InvalidOwner(s) => write!(f, "无效的机主账户: {s}"),
            InstallError::Failed { item, source } => write!(f, "{item}: {source}"),
        }
    }
}

impl std::error::Error for InstallError {}

/// Everything `install`, `uninstall`, and `switch` touch on the OS.
/// `system.rs` implements this against Windows; unit tests use `FakeSystem`.
pub trait System {
    fn reg_get(&self, key: &str, value: &str) -> Option<RegValue>;
    fn reg_set(&mut self, key: &str, value: &str, v: RegValue) -> io::Result<()>;
    fn reg_delete(&mut self, key: &str, value: Option<&str>) -> io::Result<()>;
    fn service(&self) -> Option<ServiceInfo>;
    fn service_create(&mut self, command: &str) -> io::Result<()>;
    fn service_repoint(&mut self, command: &str) -> io::Result<()>;
    fn service_stop(&mut self, wait: Duration) -> io::Result<()>;
    fn service_start(&mut self) -> io::Result<()>;
    fn service_delete(&mut self) -> io::Result<()>;
    fn firewall_set(&mut self, program: &Path) -> io::Result<()>;
    fn firewall_remove(&mut self) -> io::Result<()>;
    fn shortcut_set(&mut self, all_users: bool, target: &Path, icon: &Path) -> io::Result<()>;
    fn shortcut_remove(&mut self, all_users: bool) -> io::Result<()>;
    fn broadcast_environment(&mut self);
    fn secure_dir(&mut self, dir: &Path, mode: Mode) -> io::Result<()>;
    fn remove_dir(&mut self, dir: &Path) -> io::Result<()>;

    fn now_unix(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    fn program_data_dir(&self) -> PathBuf {
        PathBuf::from(r"C:\ProgramData\rapp")
    }

    fn local_appdata_dir(&self) -> PathBuf {
        PathBuf::from(r"C:\Users\Default\AppData\Local\rapp")
    }

    fn firewall_program(&self) -> Option<PathBuf> {
        None
    }

    fn shortcut_exists(&self, _all_users: bool) -> bool {
        false
    }

    fn shortcut_matches(&self, all_users: bool, _target: &Path, _icon: &Path) -> bool {
        self.shortcut_exists(all_users)
    }

    fn dir_exists(&self, dir: &Path) -> bool {
        dir.is_dir()
    }

    fn create_dir_all(&mut self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)
    }

    fn list_terminals(&self, _install: &Path, _mode: Mode) -> Vec<RunningTerminal> {
        Vec::new()
    }

    fn end_terminals(&mut self, _terminals: &[RunningTerminal], _wait: Duration) -> io::Result<()> {
        Ok(())
    }

    fn stop_pid(&mut self, _pid: u32, _wait: Duration) -> io::Result<()> {
        Ok(())
    }

    fn start_user_supervisor(&mut self, _exe: &Path) -> io::Result<()> {
        Ok(())
    }
}

pub fn uninstall_key(mode: Mode) -> &'static str {
    match mode {
        Mode::System => SYSTEM_UNINSTALL_KEY,
        Mode::User => USER_UNINSTALL_KEY,
    }
}

pub fn env_key(mode: Mode) -> &'static str {
    match mode {
        Mode::System => SYSTEM_ENV_KEY,
        Mode::User => USER_ENV_KEY,
    }
}

pub fn join_win(base: &Path, child: &str) -> PathBuf {
    let s = base.to_string_lossy();
    if s.contains('\\') && !s.contains('/') {
        let trimmed = s.trim_end_matches('\\');
        PathBuf::from(format!("{trimmed}\\{child}"))
    } else {
        base.join(child)
    }
}

/// Parent directory helper that handles Windows `\` paths even when tests run on Unix hosts.
fn parent_win(path: &Path) -> Option<PathBuf> {
    let s = path.to_string_lossy();
    if s.contains('\\') && !s.contains('/') {
        let trimmed = s.trim_end_matches('\\');
        let idx = trimmed.rfind('\\')?;
        if idx == 0 {
            return None;
        }
        Some(PathBuf::from(&trimmed[..idx]))
    } else {
        path.parent().map(Path::to_path_buf)
    }
}

pub fn version_dir(install: &Path, version: &str) -> PathBuf {
    join_win(install, &format!("app-{version}"))
}

pub fn service_command(install: &Path, version: &str) -> String {
    let exe = join_win(&version_dir(install, version), "rapp-svc.exe");
    format!("\"{}\" service", exe.display())
}

pub fn run_command(install: &Path, version: &str) -> String {
    let exe = join_win(&version_dir(install, version), "rapp-svc.exe");
    format!("\"{}\" user", exe.display())
}

/// Extracts the version string (`x.y.z`) from a start-entry command line such as
/// `"C:\Program Files\rapp\app-0.15.74\rapp-svc.exe" service`.
pub fn version_from_command(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    let exe = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        trimmed.split_whitespace().next()?
    };
    let normalized = exe.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    if parts.len() < 2 {
        return None;
    }
    let dir = parts[parts.len() - 2];
    dir.strip_prefix("app-").map(str::to_string)
}

fn normalize_dir(s: &str) -> String {
    let mut t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t = &t[1..t.len() - 1];
    }
    while t.len() > 3 && (t.ends_with('\\') || t.ends_with('/')) {
        t = &t[..t.len() - 1];
    }
    if t.len() > 1 && !t.ends_with(":\\") && !t.ends_with(":/") {
        t = t.trim_end_matches(['\\', '/']);
    }
    t.to_ascii_lowercase()
}

/// Case-insensitive directory comparison ignoring surrounding quotes and trailing backslashes;
/// never expands environment variables.
pub fn same_dir(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && !b.trim().is_empty() && normalize_dir(a) == normalize_dir(b)
}

/// Splits a Windows PATH value into byte ranges `(start, end)` of each `;`-delimited entry,
/// honoring double-quoted entries so semicolons inside quotes are kept intact.
fn path_entry_spans(s: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    for (i, b) in s.bytes().enumerate() {
        match b {
            b'"' => in_quotes = !in_quotes,
            b';' if !in_quotes => {
                spans.push((start, i));
                start = i + 1;
            }
            _ => {}
        }
    }
    spans.push((start, s.len()));
    spans
}

/// Returns `Some(new_path)` with `dir` appended if not already present, or `None` if already there.
/// Preserves every existing entry byte-for-byte (including trailing `;` if present).
pub fn path_with(current: &str, dir: &str) -> Option<String> {
    for (s, e) in path_entry_spans(current) {
        if same_dir(&current[s..e], dir) {
            return None;
        }
    }
    if current.is_empty() {
        Some(dir.to_string())
    } else if current.ends_with(';') {
        Some(format!("{current}{dir};"))
    } else {
        Some(format!("{current};{dir}"))
    }
}

/// Returns `Some(new_path)` with every occurrence of `dir` removed, or `None` if not present.
/// Restores the exact original string (including trailing `;` when `path_with` added it).
pub fn path_without(current: &str, dir: &str) -> Option<String> {
    let spans = path_entry_spans(current);
    let mut found = false;
    let mut cur = current.to_string();
    // Remove matching entries from right to left so earlier spans stay valid.
    for &(s, e) in spans.iter().rev() {
        if !same_dir(&cur[s..e], dir) {
            continue;
        }
        found = true;
        let has_following_semi = cur.as_bytes().get(e) == Some(&b';');
        let has_preceding_semi = s > 0 && cur.as_bytes().get(s - 1) == Some(&b';');
        if has_following_semi {
            cur.replace_range(s..=e, "");
        } else if has_preceding_semi {
            cur.replace_range((s - 1)..e, "");
        } else {
            cur.replace_range(s..e, "");
        }
    }
    found.then_some(cur)
}

/// Applies one installation item idempotently.
pub fn apply(sys: &mut dyn System, plan: &Plan, item: Item) -> io::Result<()> {
    match item {
        Item::InstallDir => {
            sys.create_dir_all(&plan.install)?;
            let bin = join_win(&plan.install, "bin");
            sys.create_dir_all(&bin)?;
            sys.secure_dir(&plan.install, plan.mode)?;
            Ok(())
        }
        Item::Settings => {
            sys.reg_set(SETTINGS_KEY, "Mode", RegValue::Sz("system".into()))?;
            if let Some(ref owner) = plan.owner {
                if !settings::valid_sid(owner) {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid owner SID"));
                }
                sys.reg_set(SETTINGS_KEY, "Owner", RegValue::Sz(owner.clone()))?;
                sys.reg_delete(SETTINGS_KEY, Some("ClaimUntil"))?;
            } else if sys.reg_get(SETTINGS_KEY, "Owner").is_none() {
                let until = sys.now_unix().saturating_add(600);
                sys.reg_set(SETTINGS_KEY, "ClaimUntil", RegValue::Sz(until.to_string()))?;
            }
            Ok(())
        }
        Item::Service => {
            let cmd = service_command(&plan.install, &plan.version);
            if sys.service().is_some() {
                sys.service_repoint(&cmd)
            } else {
                sys.service_create(&cmd)
            }
        }
        Item::RunValue => {
            let cmd = run_command(&plan.install, &plan.version);
            sys.reg_set(RUN_KEY, "rapp", RegValue::Sz(cmd))
        }
        Item::Firewall => {
            let program = join_win(&version_dir(&plan.install, &plan.version), "rapp-service.exe");
            sys.firewall_set(&program)
        }
        Item::SasPolicy => {
            let cur = sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL);
            if sys.reg_get(SETTINGS_KEY, "SasPolicyBefore").is_none() {
                match cur {
                    Some(RegValue::Dword(v)) => {
                        sys.reg_set(SETTINGS_KEY, "SasPolicyBefore", RegValue::Dword(v))?;
                    }
                    _ => {
                        sys.reg_set(SETTINGS_KEY, "SasPolicyBefore", RegValue::Sz("none".into()))?;
                    }
                }
            }
            let desired = match cur {
                Some(RegValue::Dword(2)) | Some(RegValue::Dword(3)) => 3,
                _ => 1,
            };
            sys.reg_set(SAS_POLICY_KEY, SAS_POLICY_VAL, RegValue::Dword(desired))
        }
        Item::Path => {
            let key = env_key(plan.mode);
            let bin = join_win(&plan.install, "bin").to_string_lossy().into_owned();
            let existing = sys.reg_get(key, "Path");
            let (cur_str, is_expand) = match existing {
                Some(RegValue::ExpandSz(s)) => (s, true),
                Some(RegValue::Sz(s)) => (s, false),
                _ => (String::new(), plan.mode == Mode::System),
            };
            if let Some(updated) = path_with(&cur_str, &bin) {
                let val = if is_expand {
                    RegValue::ExpandSz(updated)
                } else {
                    RegValue::Sz(updated)
                };
                sys.reg_set(key, "Path", val)?;
                sys.broadcast_environment();
            }
            Ok(())
        }
        Item::Shortcut => {
            let all_users = plan.mode == Mode::System;
            let target = join_win(&join_win(&plan.install, "bin"), "rapp.exe");
            let icon = join_win(&version_dir(&plan.install, &plan.version), "rapp-gui.exe");
            sys.shortcut_set(all_users, &target, &icon)
        }
        Item::UninstallVersion => {
            sys.reg_set(
                uninstall_key(plan.mode),
                "DisplayVersion",
                RegValue::Sz(plan.version.clone()),
            )
        }
        Item::DataDirs => match plan.mode {
            Mode::System => {
                let pd = sys.program_data_dir();
                sys.create_dir_all(&pd)?;
                sys.create_dir_all(&join_win(&pd, "logs"))?;
                sys.create_dir_all(&join_win(&pd, "update"))?;
                sys.create_dir_all(&join_win(&pd, "prelogin"))?;
                sys.secure_dir(&pd, Mode::System)?;
                Ok(())
            }
            Mode::User => {
                let local = sys.local_appdata_dir();
                sys.create_dir_all(&join_win(&local, "update"))?;
                Ok(())
            }
        },
    }
}

/// Undoes one installation item idempotently; missing state is `Ok(())`.
pub fn undo(sys: &mut dyn System, mode: Mode, install: &Path, item: Item) -> io::Result<()> {
    match item {
        Item::InstallDir => sys.remove_dir(install),
        Item::Settings => sys.reg_delete(SETTINGS_KEY, None),
        Item::Service => {
            if sys.service().is_some() {
                let _ = sys.service_stop(Duration::from_secs(20));
                sys.service_delete()?;
            }
            Ok(())
        }
        Item::RunValue => sys.reg_delete(RUN_KEY, Some("rapp")),
        Item::Firewall => sys.firewall_remove(),
        Item::SasPolicy => {
            match sys.reg_get(SETTINGS_KEY, "SasPolicyBefore") {
                Some(RegValue::Dword(old)) => {
                    sys.reg_set(SAS_POLICY_KEY, SAS_POLICY_VAL, RegValue::Dword(old))?;
                }
                Some(RegValue::Sz(s)) if s == "none" => {
                    sys.reg_delete(SAS_POLICY_KEY, Some(SAS_POLICY_VAL))?;
                }
                _ => {}
            }
            Ok(())
        }
        Item::Path => {
            let key = env_key(mode);
            let bin = join_win(install, "bin").to_string_lossy().into_owned();
            let existing = sys.reg_get(key, "Path");
            let (cur_str, is_expand) = match existing {
                Some(RegValue::ExpandSz(s)) => (s, true),
                Some(RegValue::Sz(s)) => (s, false),
                _ => return Ok(()),
            };
            if let Some(updated) = path_without(&cur_str, &bin) {
                if updated.is_empty() {
                    sys.reg_delete(key, Some("Path"))?;
                } else {
                    let val = if is_expand {
                        RegValue::ExpandSz(updated)
                    } else {
                        RegValue::Sz(updated)
                    };
                    sys.reg_set(key, "Path", val)?;
                }
                sys.broadcast_environment();
            }
            Ok(())
        }
        Item::Shortcut => sys.shortcut_remove(mode == Mode::System),
        Item::UninstallVersion => {
            sys.reg_delete(uninstall_key(mode), Some("DisplayVersion"))?;
            if mode == Mode::User {
                let _ = sys.reg_delete(USER_SETTINGS_KEY, None);
            }
            Ok(())
        }
        Item::DataDirs => {
            let local = sys.local_appdata_dir();
            let _ = sys.remove_dir(&join_win(&local, "update"));
            let _ = sys.remove_dir(&join_win(&local, "speech"));
            if mode == Mode::System {
                let pd = sys.program_data_dir();
                sys.remove_dir(&pd)?;
            }
            Ok(())
        }
    }
}

/// Verifies whether `item` matches `plan` on `sys`.
pub fn check(sys: &dyn System, plan: &Plan, item: Item) -> bool {
    match item {
        Item::InstallDir => sys.dir_exists(&plan.install),
        Item::Settings => {
            let mode_ok = sys.reg_get(SETTINGS_KEY, "Mode") == Some(RegValue::Sz("system".into()));
            let owner_ok = match plan.owner.as_deref() {
                Some(o) => sys.reg_get(SETTINGS_KEY, "Owner") == Some(RegValue::Sz(o.into())),
                None => {
                    sys.reg_get(SETTINGS_KEY, "Owner").is_some()
                        || sys.reg_get(SETTINGS_KEY, "ClaimUntil").is_some()
                }
            };
            mode_ok && owner_ok
        }
        Item::Service => {
            let want = service_command(&plan.install, &plan.version);
            sys.service()
                .is_some_and(|s| s.auto_start && s.command.eq_ignore_ascii_case(&want))
        }
        Item::RunValue => {
            let want = run_command(&plan.install, &plan.version);
            matches!(sys.reg_get(RUN_KEY, "rapp"), Some(RegValue::Sz(v)) if v.eq_ignore_ascii_case(&want))
        }
        Item::Firewall => {
            let want = join_win(&version_dir(&plan.install, &plan.version), "rapp-service.exe");
            sys.firewall_program()
                .is_some_and(|p| same_dir(&p.to_string_lossy(), &want.to_string_lossy()))
        }
        Item::SasPolicy => matches!(
            sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL),
            Some(RegValue::Dword(1 | 3))
        ),
        Item::Path => {
            let key = env_key(plan.mode);
            let bin = join_win(&plan.install, "bin").to_string_lossy().into_owned();
            match sys.reg_get(key, "Path") {
                Some(RegValue::ExpandSz(s)) | Some(RegValue::Sz(s)) => {
                    path_with(&s, &bin).is_none()
                }
                _ => false,
            }
        }
        Item::Shortcut => sys.shortcut_exists(plan.mode == Mode::System),
        Item::UninstallVersion => {
            sys.reg_get(uninstall_key(plan.mode), "DisplayVersion")
                == Some(RegValue::Sz(plan.version.clone()))
        }
        Item::DataDirs => match plan.mode {
            Mode::System => {
                let pd = sys.program_data_dir();
                sys.dir_exists(&join_win(&pd, "logs")) && sys.dir_exists(&join_win(&pd, "update"))
            }
            Mode::User => sys.dir_exists(&join_win(&sys.local_appdata_dir(), "update")),
        },
    }
}

/// Removes user-mode startup, user PATH, and user Start Menu shortcut leftovers
/// (idempotent; safe to call both from elevated `install --mode system` and from
/// `claim-owner` running as the original interactive user).
pub fn cleanup_user_mode_leftovers(sys: &mut dyn System) {
    let placeholder = Path::new("");
    if let Some(RegValue::Sz(run_cmd)) = sys.reg_get(RUN_KEY, "rapp") {
        let _ = undo(sys, Mode::User, placeholder, Item::RunValue);
        if let Some(user_install) = install_dir_from_cmd(&run_cmd) {
            let _ = undo(sys, Mode::User, &user_install, Item::Path);
        }
        let _ = undo(sys, Mode::User, placeholder, Item::Shortcut);
    }
    // Also clean up leftover default per-user PATH and Start Menu shortcut in case a prior
    // interrupted install already removed `HKCU\...\Run\rapp`.
    if let Some(local_parent) = parent_win(&sys.local_appdata_dir()) {
        let default_user_install = join_win(&join_win(&local_parent, "Programs"), "rapp");
        let _ = undo(sys, Mode::User, &default_user_install, Item::Path);
    }
    if sys.shortcut_exists(false) {
        let _ = undo(sys, Mode::User, placeholder, Item::Shortcut);
    }
}

/// Installs or updates all items of `plan.mode`.
/// - User mode refuses if the system service exists.
/// - System mode cleans up user-mode leftovers (`RunValue`, user `Path`, user `Shortcut`).
/// - On failure during a fresh install, undoes the items applied in this run in reverse order.
///   On failure during an upgrade over an existing install, leaves the old installation intact.
pub fn install(sys: &mut dyn System, plan: &Plan) -> Result<(), InstallError> {
    install_with_report(sys, plan, &mut |_, _| {})
}

pub fn install_with_report(
    sys: &mut dyn System,
    plan: &Plan,
    report: &mut dyn FnMut(Item, &io::Result<()>),
) -> Result<(), InstallError> {
    if let Some(ref o) = plan.owner {
        if !settings::valid_sid(o) {
            return Err(InstallError::InvalidOwner(o.clone()));
        }
    }

    // 1. Check / remove the other mode's leftovers.
    match plan.mode {
        Mode::User => {
            if sys.service().is_some() {
                return Err(InstallError::OtherModeExists(
                    ERR_SYSTEM_ALREADY_INSTALLED.into(),
                ));
            }
        }
        Mode::System => {
            cleanup_user_mode_leftovers(sys);
        }
    }

    let had_previous = match plan.mode {
        Mode::System => sys.service().is_some(),
        Mode::User => sys.reg_get(RUN_KEY, "rapp").is_some(),
    };

    // 2. Apply each item in order.
    let mut applied = Vec::new();
    for &item in items(plan.mode) {
        let res = apply(sys, plan, item);
        report(item, &res);
        match res {
            Ok(()) => applied.push(item),
            Err(source) => {
                // 3. Roll back only on a fresh install.
                if !had_previous {
                    for &prev in applied.iter().rev() {
                        let _ = undo(sys, plan.mode, &plan.install, prev);
                    }
                }
                return Err(InstallError::Failed { item, source });
            }
        }
    }
    Ok(())
}

fn install_dir_from_cmd(cmd: &str) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    let exe = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        trimmed.split_whitespace().next()?
    };
    let exe_p = Path::new(exe);
    let ver_dir = crate::layout::version_dir_of(exe_p)?;
    crate::layout::version_dir_of(&ver_dir)
}

/// Undoes every item of `mode` in reverse order, continuing after failures and returning all errors.
pub fn uninstall(sys: &mut dyn System, mode: Mode, install: &Path) -> Vec<(Item, io::Error)> {
    uninstall_with_report(sys, mode, install, &mut |_, _| {})
}

pub fn uninstall_with_report(
    sys: &mut dyn System,
    mode: Mode,
    install: &Path,
    report: &mut dyn FnMut(Item, &io::Result<()>),
) -> Vec<(Item, io::Error)> {
    let mut errors = Vec::new();
    for &item in items(mode).iter().rev() {
        let res = undo(sys, mode, install, item);
        report(item, &res);
        if let Err(e) = res {
            errors.push((item, e));
        }
    }
    errors
}

/// Outcome of `uninstall_checked` (enforcing the running-terminals guard).
#[derive(Debug)]
pub enum UninstallOutcome {
    Ok,
    TerminalsRunning(Vec<RunningTerminal>),
    Errors(Vec<(Item, io::Error)>),
}

pub fn uninstall_checked(
    sys: &mut dyn System,
    mode: Mode,
    install: &Path,
    end_terminals: bool,
    report: &mut dyn FnMut(Item, &io::Result<()>),
) -> UninstallOutcome {
    let terms = sys.list_terminals(install, mode);
    if !terms.is_empty() {
        if !end_terminals {
            return UninstallOutcome::TerminalsRunning(terms);
        }
        let _ = sys.end_terminals(&terms, Duration::from_secs(5));
    }
    let errs = uninstall_with_report(sys, mode, install, report);
    if errs.is_empty() {
        UninstallOutcome::Ok
    } else {
        UninstallOutcome::Errors(errs)
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Snapshot {
        pub reg: BTreeMap<String, BTreeMap<String, RegValue>>,
        pub service: Option<ServiceInfo>,
        pub firewall: Option<PathBuf>,
        pub shortcuts: BTreeMap<bool, (PathBuf, PathBuf)>,
        pub dirs: BTreeSet<String>,
        pub secured: BTreeSet<String>,
    }

    pub struct FakeSystem {
        pub reg: BTreeMap<String, BTreeMap<String, RegValue>>,
        pub service: Option<ServiceInfo>,
        pub firewall: Option<PathBuf>,
        pub shortcuts: BTreeMap<bool, (PathBuf, PathBuf)>,
        pub dirs: BTreeSet<String>,
        pub secured: BTreeSet<String>,
        pub broadcasts: usize,
        pub now: u64,
        pub program_data: PathBuf,
        pub local_appdata: PathBuf,
        pub terminals: Vec<RunningTerminal>,
        pub ended_terminals: Vec<u32>,
        pub stopped_pids: Vec<u32>,
        pub started_user_exes: Vec<PathBuf>,
        pub fail_on_reg_set: Option<String>,
        pub fail_on_firewall: bool,
        pub fail_on_shortcut: bool,
        pub fail_on_service_start: bool,
        pub fail_on_service_stop: bool,
        pub fail_on_service_repoint: bool,
    }

    impl Default for FakeSystem {
        fn default() -> Self {
            Self {
                reg: BTreeMap::new(),
                service: None,
                firewall: None,
                shortcuts: BTreeMap::new(),
                dirs: BTreeSet::new(),
                secured: BTreeSet::new(),
                broadcasts: 0,
                now: 1_700_000_000,
                program_data: PathBuf::from(r"C:\ProgramData\rapp"),
                local_appdata: PathBuf::from(r"C:\Users\alice\AppData\Local\rapp"),
                terminals: Vec::new(),
                ended_terminals: Vec::new(),
                stopped_pids: Vec::new(),
                started_user_exes: Vec::new(),
                fail_on_reg_set: None,
                fail_on_firewall: false,
                fail_on_shortcut: false,
                fail_on_service_start: false,
                fail_on_service_stop: false,
                fail_on_service_repoint: false,
            }
        }
    }

    impl FakeSystem {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn snapshot(&self) -> Snapshot {
            let reg = self
                .reg
                .iter()
                .filter(|(_, m)| !m.is_empty())
                .map(|(k, m)| (k.clone(), m.clone()))
                .collect();
            Snapshot {
                reg,
                service: self.service.clone(),
                firewall: self.firewall.clone(),
                shortcuts: self.shortcuts.clone(),
                dirs: self.dirs.clone(),
                secured: self.secured.clone(),
            }
        }

        fn dir_key(p: &Path) -> String {
            normalize_dir(&p.to_string_lossy())
        }
    }

    impl System for FakeSystem {
        fn reg_get(&self, key: &str, value: &str) -> Option<RegValue> {
            self.reg.get(key)?.get(value).cloned()
        }

        fn reg_set(&mut self, key: &str, value: &str, v: RegValue) -> io::Result<()> {
            if self.fail_on_reg_set.as_deref() == Some(value)
                || self.fail_on_reg_set.as_deref() == Some(key)
            {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "injected reg_set failure"));
            }
            self.reg
                .entry(key.to_string())
                .or_default()
                .insert(value.to_string(), v);
            Ok(())
        }

        fn reg_delete(&mut self, key: &str, value: Option<&str>) -> io::Result<()> {
            match value {
                Some(v) => {
                    if let Some(m) = self.reg.get_mut(key) {
                        m.remove(v);
                        if m.is_empty() {
                            self.reg.remove(key);
                        }
                    }
                }
                None => {
                    self.reg.remove(key);
                }
            }
            Ok(())
        }

        fn service(&self) -> Option<ServiceInfo> {
            self.service.clone()
        }

        fn service_create(&mut self, command: &str) -> io::Result<()> {
            self.service = Some(ServiceInfo {
                command: command.to_string(),
                auto_start: true,
                running: false,
            });
            Ok(())
        }

        fn service_repoint(&mut self, command: &str) -> io::Result<()> {
            if self.fail_on_service_repoint {
                return Err(io::Error::other("injected repoint failure"));
            }
            match self.service.as_mut() {
                Some(s) => {
                    s.command = command.to_string();
                    s.auto_start = true;
                    Ok(())
                }
                None => self.service_create(command),
            }
        }

        fn service_stop(&mut self, _wait: Duration) -> io::Result<()> {
            if self.fail_on_service_stop {
                return Err(io::Error::other("injected stop failure"));
            }
            if let Some(s) = self.service.as_mut() {
                s.running = false;
            }
            Ok(())
        }

        fn service_start(&mut self) -> io::Result<()> {
            if self.fail_on_service_start {
                return Err(io::Error::other("injected start failure"));
            }
            match self.service.as_mut() {
                Some(s) => {
                    s.running = true;
                    Ok(())
                }
                None => Err(io::Error::new(io::ErrorKind::NotFound, "no service")),
            }
        }

        fn service_delete(&mut self) -> io::Result<()> {
            self.service = None;
            Ok(())
        }

        fn firewall_set(&mut self, program: &Path) -> io::Result<()> {
            if self.fail_on_firewall {
                return Err(io::Error::other("injected firewall failure"));
            }
            self.firewall = Some(program.to_path_buf());
            Ok(())
        }

        fn firewall_remove(&mut self) -> io::Result<()> {
            if self.fail_on_firewall {
                return Err(io::Error::other("injected firewall remove failure"));
            }
            self.firewall = None;
            Ok(())
        }

        fn shortcut_set(&mut self, all_users: bool, target: &Path, icon: &Path) -> io::Result<()> {
            if self.fail_on_shortcut {
                return Err(io::Error::other("injected shortcut failure"));
            }
            self.shortcuts
                .insert(all_users, (target.to_path_buf(), icon.to_path_buf()));
            Ok(())
        }

        fn shortcut_remove(&mut self, all_users: bool) -> io::Result<()> {
            if self.fail_on_shortcut {
                return Err(io::Error::other("injected shortcut remove failure"));
            }
            self.shortcuts.remove(&all_users);
            Ok(())
        }

        fn broadcast_environment(&mut self) {
            self.broadcasts += 1;
        }

        fn secure_dir(&mut self, dir: &Path, _mode: Mode) -> io::Result<()> {
            self.secured.insert(Self::dir_key(dir));
            Ok(())
        }

        fn remove_dir(&mut self, dir: &Path) -> io::Result<()> {
            let prefix = Self::dir_key(dir);
            let child_prefix = format!("{prefix}\\");
            self.dirs
                .retain(|d| d != &prefix && !d.starts_with(&child_prefix));
            self.secured
                .retain(|d| d != &prefix && !d.starts_with(&child_prefix));
            Ok(())
        }

        fn now_unix(&self) -> u64 {
            self.now
        }

        fn program_data_dir(&self) -> PathBuf {
            self.program_data.clone()
        }

        fn local_appdata_dir(&self) -> PathBuf {
            self.local_appdata.clone()
        }

        fn firewall_program(&self) -> Option<PathBuf> {
            self.firewall.clone()
        }

        fn shortcut_exists(&self, all_users: bool) -> bool {
            self.shortcuts.contains_key(&all_users)
        }

        fn shortcut_matches(&self, all_users: bool, target: &Path, icon: &Path) -> bool {
            self.shortcuts
                .get(&all_users)
                .is_some_and(|(t, i)| {
                    same_dir(&t.to_string_lossy(), &target.to_string_lossy())
                        && same_dir(&i.to_string_lossy(), &icon.to_string_lossy())
                })
        }

        fn dir_exists(&self, dir: &Path) -> bool {
            self.dirs.contains(&Self::dir_key(dir))
        }

        fn create_dir_all(&mut self, dir: &Path) -> io::Result<()> {
            self.dirs.insert(Self::dir_key(dir));
            Ok(())
        }

        fn list_terminals(&self, _install: &Path, _mode: Mode) -> Vec<RunningTerminal> {
            self.terminals.clone()
        }

        fn end_terminals(&mut self, terminals: &[RunningTerminal], _wait: Duration) -> io::Result<()> {
            for t in terminals {
                self.ended_terminals.push(t.pid);
            }
            self.terminals.clear();
            Ok(())
        }

        fn stop_pid(&mut self, pid: u32, _wait: Duration) -> io::Result<()> {
            self.stopped_pids.push(pid);
            Ok(())
        }

        fn start_user_supervisor(&mut self, exe: &Path) -> io::Result<()> {
            self.started_user_exes.push(exe.to_path_buf());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeSystem;
    use super::*;

    const ALICE_SID: &str = "S-1-5-21-1000-2000-3000-1001";

    fn sys_plan() -> Plan {
        Plan {
            mode: Mode::System,
            install: PathBuf::from(r"C:\Program Files\rapp"),
            version: "0.15.74".into(),
            owner: Some(ALICE_SID.into()),
        }
    }

    fn user_plan() -> Plan {
        Plan {
            mode: Mode::User,
            install: PathBuf::from(r"C:\Users\alice\AppData\Local\Programs\rapp"),
            version: "0.15.74".into(),
            owner: None,
        }
    }

    #[test]
    fn path_table() {
        let orig = r#"C:\a;"C:\b c";%SystemRoot%\x;"#;
        let ours = r"C:\Program Files\rapp\bin";
        let added = path_with(orig, ours).unwrap();
        assert_eq!(added, format!(r#"{orig}{ours};"#));

        // Mixed case, quotes, and trailing backslash count as already present.
        assert_eq!(path_with(&added, r"c:\program files\rapp\bin\"), None);
        assert_eq!(path_with(&added, r#""C:\PROGRAM FILES\RAPP\BIN""#), None);
        assert_eq!(path_with(orig, r"C:\b c"), None);

        // Removal restores the exact original string including trailing `;`.
        assert_eq!(path_without(&added, ours).as_deref(), Some(orig));
        assert_eq!(path_without(orig, ours), None);

        // Without trailing `;` also round-trips byte-for-byte.
        let orig2 = r"C:\a;%SystemRoot%\System32";
        let added2 = path_with(orig2, ours).unwrap();
        assert_eq!(added2, format!("{orig2};{ours}"));
        assert_eq!(path_without(&added2, ours).as_deref(), Some(orig2));

        // ExpandSz stays ExpandSz across install and uninstall.
        let mut sys = FakeSystem::new();
        sys.reg_set(SYSTEM_ENV_KEY, "Path", RegValue::ExpandSz(orig.into()))
            .unwrap();
        let p = sys_plan();
        apply(&mut sys, &p, Item::Path).unwrap();
        assert_eq!(
            sys.reg_get(SYSTEM_ENV_KEY, "Path"),
            Some(RegValue::ExpandSz(added))
        );
        undo(&mut sys, Mode::System, &p.install, Item::Path).unwrap();
        assert_eq!(
            sys.reg_get(SYSTEM_ENV_KEY, "Path"),
            Some(RegValue::ExpandSz(orig.into()))
        );
    }

    #[test]
    fn install_then_uninstall_leaves_fake_system_equal() {
        for plan in [sys_plan(), user_plan()] {
            let mut sys = FakeSystem::new();
            sys.reg_set(
                env_key(plan.mode),
                "Path",
                RegValue::ExpandSz(r#"C:\a;"C:\b c";%SystemRoot%\x;"#.into()),
            )
            .unwrap();
            let before = sys.snapshot();

            install(&mut sys, &plan).unwrap();
            for &item in items(plan.mode) {
                assert!(check(&sys, &plan, item), "item {item} should pass check");
            }

            let errs = uninstall(&mut sys, plan.mode, &plan.install);
            assert!(errs.is_empty(), "unexpected uninstall errors: {errs:?}");
            assert_eq!(sys.snapshot(), before, "mode {:?} left state behind", plan.mode);
        }
    }

    #[test]
    fn install_twice_is_the_same_as_once() {
        for plan in [sys_plan(), user_plan()] {
            let mut sys = FakeSystem::new();
            install(&mut sys, &plan).unwrap();
            let once = sys.snapshot();
            install(&mut sys, &plan).unwrap();
            assert_eq!(sys.snapshot(), once);
        }
    }

    #[test]
    fn sas_policy_restores_absence_and_value() {
        // 1. Absent -> set 1 -> restored to absent
        let mut sys = FakeSystem::new();
        let p = sys_plan();
        apply(&mut sys, &p, Item::SasPolicy).unwrap();
        assert_eq!(sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL), Some(RegValue::Dword(1)));
        undo(&mut sys, Mode::System, &p.install, Item::SasPolicy).unwrap();
        assert_eq!(sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL), None);

        // 2. 0 -> set 1 -> restored to 0
        let mut sys = FakeSystem::new();
        sys.reg_set(SAS_POLICY_KEY, SAS_POLICY_VAL, RegValue::Dword(0)).unwrap();
        apply(&mut sys, &p, Item::SasPolicy).unwrap();
        assert_eq!(sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL), Some(RegValue::Dword(1)));
        // Re-applying never overwrites SasPolicyBefore!
        apply(&mut sys, &p, Item::SasPolicy).unwrap();
        undo(&mut sys, Mode::System, &p.install, Item::SasPolicy).unwrap();
        assert_eq!(sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL), Some(RegValue::Dword(0)));

        // 3. 2 -> set 3 -> restored to 2
        let mut sys = FakeSystem::new();
        sys.reg_set(SAS_POLICY_KEY, SAS_POLICY_VAL, RegValue::Dword(2)).unwrap();
        apply(&mut sys, &p, Item::SasPolicy).unwrap();
        assert_eq!(sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL), Some(RegValue::Dword(3)));
        undo(&mut sys, Mode::System, &p.install, Item::SasPolicy).unwrap();
        assert_eq!(sys.reg_get(SAS_POLICY_KEY, SAS_POLICY_VAL), Some(RegValue::Dword(2)));
    }

    #[test]
    fn system_install_removes_user_mode_leftovers() {
        let mut sys = FakeSystem::new();
        let up = user_plan();
        install(&mut sys, &up).unwrap();
        assert!(sys.reg_get(RUN_KEY, "rapp").is_some());
        assert!(sys.shortcut_exists(false));

        let sp = sys_plan();
        install(&mut sys, &sp).unwrap();
        assert_eq!(sys.reg_get(RUN_KEY, "rapp"), None);
        assert!(!sys.shortcut_exists(false));
        assert!(sys.reg_get(USER_ENV_KEY, "Path").is_none());
        assert!(check(&sys, &sp, Item::Service));
    }

    #[test]
    fn cleanup_user_mode_leftovers_works_even_after_run_value_already_removed() {
        let mut sys = FakeSystem::new();
        let up = user_plan();
        install(&mut sys, &up).unwrap();
        // Simulate a prior interrupted run that removed Run but left user PATH & Shortcut.
        undo(&mut sys, Mode::User, &up.install, Item::RunValue).unwrap();
        assert_eq!(sys.reg_get(RUN_KEY, "rapp"), None);
        assert!(sys.shortcut_exists(false));
        assert!(sys.reg_get(USER_ENV_KEY, "Path").is_some());

        cleanup_user_mode_leftovers(&mut sys);
        assert!(!sys.shortcut_exists(false));
        assert!(sys.reg_get(USER_ENV_KEY, "Path").is_none());
    }

    #[test]
    fn user_install_refuses_when_service_exists() {
        let mut sys = FakeSystem::new();
        install(&mut sys, &sys_plan()).unwrap();
        let before = sys.snapshot();

        let err = install(&mut sys, &user_plan()).unwrap_err();
        match err {
            InstallError::OtherModeExists(msg) => assert_eq!(msg, ERR_SYSTEM_ALREADY_INSTALLED),
            other => panic!("expected OtherModeExists, got {other:?}"),
        }
        assert_eq!(sys.snapshot(), before);
    }

    #[test]
    fn failed_item_undoes_this_runs_items_on_a_fresh_install_only() {
        // Fresh install: failure rolls back everything applied so far.
        let mut sys = FakeSystem::new();
        let before = sys.snapshot();
        sys.fail_on_firewall = true;
        let err = install(&mut sys, &sys_plan()).unwrap_err();
        assert!(matches!(err, InstallError::Failed { item: Item::Firewall, .. }));
        assert_eq!(sys.snapshot(), before);

        // Upgrade over existing install: failure does NOT undo existing installation.
        let mut sys = FakeSystem::new();
        let v1 = sys_plan();
        install(&mut sys, &v1).unwrap();
        sys.fail_on_shortcut = true;
        let mut v2 = sys_plan();
        v2.version = "0.16.0".into();
        let err = install(&mut sys, &v2).unwrap_err();
        assert!(matches!(err, InstallError::Failed { item: Item::Shortcut, .. }));
        // Service and settings are still intact (not wiped!).
        assert!(sys.service().is_some());
        assert!(sys.reg_get(SETTINGS_KEY, "Mode").is_some());
    }

    #[test]
    fn silent_owner_is_written_and_no_claim_window() {
        let mut sys = FakeSystem::new();
        let p = sys_plan();
        install(&mut sys, &p).unwrap();
        assert_eq!(sys.reg_get(SETTINGS_KEY, "Owner"), Some(RegValue::Sz(ALICE_SID.into())));
        assert_eq!(sys.reg_get(SETTINGS_KEY, "ClaimUntil"), None);

        // Without owner: opens 10-minute claim window.
        let mut sys2 = FakeSystem::new();
        sys2.now = 1_000;
        let mut interactive = sys_plan();
        interactive.owner = None;
        install(&mut sys2, &interactive).unwrap();
        assert_eq!(sys2.reg_get(SETTINGS_KEY, "Owner"), None);
        assert_eq!(sys2.reg_get(SETTINGS_KEY, "ClaimUntil"), Some(RegValue::Sz("1600".into())));
    }

    #[test]
    fn uninstall_goes_on_after_a_failing_item() {
        let mut sys = FakeSystem::new();
        let p = sys_plan();
        install(&mut sys, &p).unwrap();
        sys.fail_on_firewall = true;
        let errs = uninstall(&mut sys, Mode::System, &p.install);
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].0, Item::Firewall);
        // Items after Firewall in reverse order (Service, Settings, InstallDir) were still undone!
        assert!(sys.service().is_none());
        assert_eq!(sys.reg_get(SETTINGS_KEY, "Mode"), None);
        assert!(!sys.dir_exists(&p.install));
    }

    #[test]
    fn uninstall_refuses_with_terminals_unless_told() {
        let mut sys = FakeSystem::new();
        let p = user_plan();
        install(&mut sys, &p).unwrap();
        sys.terminals.push(RunningTerminal {
            pid: 4242,
            user: "alice".into(),
            title: "PowerShell".into(),
        });
        let before = sys.snapshot();

        // Without --end-terminals: refused and system untouched.
        let out = uninstall_checked(&mut sys, Mode::User, &p.install, false, &mut |_, _| {});
        assert!(matches!(out, UninstallOutcome::TerminalsRunning(ref v) if v.len() == 1 && v[0].pid == 4242));
        assert_eq!(sys.snapshot(), before);

        // With --end-terminals: terminals ended first, then uninstalled.
        let out = uninstall_checked(&mut sys, Mode::User, &p.install, true, &mut |_, _| {});
        assert!(matches!(out, UninstallOutcome::Ok));
        assert_eq!(sys.ended_terminals, vec![4242]);
        assert!(sys.reg_get(RUN_KEY, "rapp").is_none());
    }
}
