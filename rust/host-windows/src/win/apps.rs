//! Running application listing, process lookup, app launch outside Job Object, and `TargetOps` (Task 4).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rapp_host_core::cli::SharedApp;
use rapp_host_core::platform::{DisplayInfo, OpenError, TargetOps};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HWND, MAX_PATH};
use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::Win32::System::Com::{
    CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    STARTUPINFOW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::appid::{app_id, fallback_name, is_frame_host, is_never_close, same_app};
use crate::launchplan::{sources, valid_app_id, Source};
use crate::win::displays::{
    enumerate_monitors, find_monitor, monitor_for_pixel_rect, utf16_slice_to_string,
};
use crate::win::windows::{
    bring_to_front, enumerate_windows, exe_metadata, exe_path_for_pid, resolve_window_owner,
    restore_minimized,
};

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Lists running applications that own at least one eligible non-system top-level window.
pub fn list_applications() -> Vec<SharedApp> {
    let mut by_id: HashMap<String, String> = HashMap::new();
    for w in enumerate_windows(None) {
        by_id.entry(w.app_id).or_insert(w.app_name);
    }
    let mut apps: Vec<SharedApp> = by_id
        .into_iter()
        .map(|(app, name)| SharedApp { app, name })
        .collect();
    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.app.cmp(&b.app))
    });
    apps
}

/// True when at least one running process has an executable matching `target_id`.
pub fn any_process_with_app_id(target_id: &str) -> bool {
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return false;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = false;
    if unsafe { Process32FirstW(snap, &mut entry).is_ok() } {
        loop {
            let exe = utf16_slice_to_string(&entry.szExeFile);
            if same_app(&exe, target_id) {
                found = true;
                break;
            }
            if unsafe { Process32NextW(snap, &mut entry).is_err() } {
                break;
            }
        }
    }
    let _ = unsafe { CloseHandle(snap) };
    found
}

fn expand_env(raw: &str) -> String {
    let wide = to_wide_null(raw);
    let needed = unsafe { ExpandEnvironmentStringsW(PCWSTR(wide.as_ptr()), None) };
    if needed == 0 {
        return raw.to_string();
    }
    let mut buf = vec![0u16; needed as usize];
    let written = unsafe { ExpandEnvironmentStringsW(PCWSTR(wide.as_ptr()), Some(&mut buf)) };
    if written == 0 {
        return raw.to_string();
    }
    utf16_slice_to_string(&buf)
}

fn query_app_paths_in_root(root: HKEY, id: &str) -> Option<PathBuf> {
    let subkey = to_wide_null(&format!(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{id}"
    ));
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), Some(0), KEY_READ, &mut hkey).is_err() }
    {
        return None;
    }
    let mut value_type = REG_VALUE_TYPE(0);
    let mut bytes: u32 = 0;
    let res = unsafe {
        RegQueryValueExW(hkey, PCWSTR::null(), None, Some(&mut value_type), None, Some(&mut bytes))
    };
    let found = if res.is_ok() && bytes >= 2 && (value_type == REG_SZ || value_type == REG_EXPAND_SZ)
    {
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        if unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR::null(),
                None,
                Some(&mut value_type),
                Some(buf.as_mut_ptr().cast::<u8>()),
                Some(&mut bytes),
            )
            .is_ok()
        } {
            let mut text = utf16_slice_to_string(&buf).trim().trim_matches('"').to_string();
            if value_type == REG_EXPAND_SZ {
                text = expand_env(&text);
            }
            let p = PathBuf::from(text);
            if p.is_file() { Some(p) } else { None }
        } else {
            None
        }
    } else {
        None
    };
    let _ = unsafe { RegCloseKey(hkey) };
    found
}

fn resolve_lnk_target(lnk_path: &Path) -> Option<PathBuf> {
    let link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let persist: IPersistFile = link.cast().ok()?;
    let wide = to_wide_null(&lnk_path.to_string_lossy());
    unsafe { persist.Load(PCWSTR(wide.as_ptr()), STGM_READ) }.ok()?;
    let mut target = [0u16; MAX_PATH as usize * 2];
    unsafe { link.GetPath(&mut target, std::ptr::null_mut(), 0) }.ok()?;
    let text = utf16_slice_to_string(&target);
    if text.is_empty() {
        return None;
    }
    let p = PathBuf::from(text);
    if p.is_file() { Some(p) } else { None }
}

fn search_start_menu_dir(dir: &Path, target_id: &str, depth: usize) -> Option<PathBuf> {
    if depth > 4 {
        return None;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = search_start_menu_dir(&path, target_id, depth + 1) {
                return Some(found);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            if let Some(target) = resolve_lnk_target(&path) {
                if same_app(&app_id(&target.to_string_lossy()), target_id) {
                    return Some(target);
                }
            }
        }
    }
    None
}

fn find_in_start_menu(target_id: &str) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(progdata) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(progdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    for root in roots {
        if let Some(found) = search_start_menu_dir(&root, target_id, 0) {
            return Some(found);
        }
    }
    None
}

fn find_in_path(target_id: &str) -> Option<PathBuf> {
    let wide = to_wide_null(target_id);
    let mut buf = vec![0u16; 1024];
    let len = unsafe { SearchPathW(PCWSTR::null(), PCWSTR(wide.as_ptr()), PCWSTR::null(), Some(&mut buf), None) };
    if len == 0 || (len as usize) >= buf.len() {
        return None;
    }
    let p = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
    if p.is_file() { Some(p) } else { None }
}

/// Locates an executable following `launchplan::sources()` order (App Paths -> Start Menu -> PATH).
pub fn find_executable(target_id: &str) -> Option<PathBuf> {
    if !valid_app_id(target_id) {
        return None;
    }
    for src in sources() {
        let found = match src {
            Source::AppPaths => query_app_paths_in_root(HKEY_CURRENT_USER, target_id)
                .or_else(|| query_app_paths_in_root(HKEY_LOCAL_MACHINE, target_id)),
            Source::StartMenu => find_in_start_menu(target_id),
            Source::Path => find_in_path(target_id),
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Launches `exe` outside our Job Object (Probe T5: `CREATE_BREAKAWAY_FROM_JOB`, retrying without
/// the flag if an outer non-breakaway job returns `ERROR_ACCESS_DENIED`).
pub fn spawn_detached(exe: &Path) -> Result<(), String> {
    let app_w = to_wide_null(&exe.to_string_lossy());
    let cmd_w = to_wide_null(&format!("\"{}\"", exe.to_string_lossy()));
    let work_dir_w = exe.parent().map(|p| to_wide_null(&p.to_string_lossy()));
    let work_dir = work_dir_w.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));

    let try_spawn = |flags: PROCESS_CREATION_FLAGS| -> windows::core::Result<()> {
        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        let mut cmd_copy = cmd_w.clone();
        unsafe {
            CreateProcessW(
                PCWSTR(app_w.as_ptr()),
                Some(PWSTR(cmd_copy.as_mut_ptr())),
                None,
                None,
                false,
                flags,
                None,
                work_dir,
                &si,
                &mut pi,
            )?;
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
        }
        Ok(())
    };

    match try_spawn(CREATE_BREAKAWAY_FROM_JOB) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            try_spawn(PROCESS_CREATION_FLAGS(0)).map_err(|e2| format!("could not start {}: {e2}", exe.display()))
        }
        Err(e) => Err(format!("could not start {}: {e}", exe.display())),
    }
}

/// Ensures `target_id` is running with an eligible window, launching it if needed and waiting up to 10 s.
/// A running app with no eligible window gets its frontmost minimized window restored; with none to
/// restore (hidden in the tray, closed to the background) and still no window after 2 s, it is
/// started once more, like the reopen on macOS: a single-instance app shows its window again.
pub fn ensure_app_running(target_id: &str) -> Result<(), OpenError> {
    if !valid_app_id(target_id) {
        return Err(OpenError::NotFound(target_id.to_string()));
    }
    if !enumerate_windows(Some(target_id)).is_empty() {
        return Ok(());
    }
    let mut start_again_at = None;
    if !any_process_with_app_id(target_id) {
        let exe = find_executable(target_id)
            .ok_or_else(|| OpenError::NotFound(target_id.to_string()))?;
        spawn_detached(&exe).map_err(OpenError::Other)?;
    } else if !restore_minimized(target_id) {
        // Not at once: a process that has just started may still be creating its window.
        start_again_at = Some(Instant::now() + Duration::from_secs(2));
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if !enumerate_windows(Some(target_id)).is_empty() {
            return Ok(());
        }
        if start_again_at.is_some_and(|at| Instant::now() >= at) {
            start_again_at = None;
            if let Some(exe) = find_executable(target_id) {
                let _ = spawn_detached(&exe);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if any_process_with_app_id(target_id) {
        Ok(())
    } else {
        Err(OpenError::Other(format!("{target_id} did not open a window")))
    }
}

/// Quiet check for probe sessions (`Platform::open_quiet`): succeeds only when `target_id` already has an
/// eligible window; never launches the app, never raises or restores any window, and never waits.
pub fn ensure_app_running_quiet(target_id: &str) -> Result<(), OpenError> {
    if !valid_app_id(target_id) {
        return Err(OpenError::NotFound(target_id.to_string()));
    }
    if !enumerate_windows(Some(target_id)).is_empty() {
        Ok(())
    } else {
        Err(OpenError::Other(format!("{target_id} is not running")))
    }
}

/// `TargetOps` for a desktop session (`desktop:` or `desktop:<display_id>`).
pub struct DesktopTargetOps {
    display_id: u32,
    title: String,
    last_info: DisplayInfo,
}

impl DesktopTargetOps {
    pub fn new(display_id: u32, title: String, info: DisplayInfo) -> Self {
        Self { display_id, title, last_info: info }
    }
}

impl TargetOps for DesktopTargetOps {
    fn alive(&mut self) -> bool {
        find_monitor(Some(self.display_id)).is_some()
    }

    fn name(&self) -> String {
        self.title.clone()
    }

    fn version(&self) -> Option<String> {
        None
    }

    fn pid(&self) -> i32 {
        0
    }

    fn display(&mut self) -> DisplayInfo {
        if let Some(m) = find_monitor(Some(self.display_id)) {
            self.last_info = m.to_display_info();
        }
        self.last_info
    }

    fn activate(&mut self) -> bool {
        true
    }

    fn frontmost(&mut self) -> bool {
        true
    }
}

/// `TargetOps` for a single-application session.
pub struct AppTargetOps {
    app_id: String,
    display_name: String,
    version: Option<String>,
    last_pid: i32,
    last_display: DisplayInfo,
}

impl AppTargetOps {
    pub fn new(app_id: String) -> Self {
        let windows = enumerate_windows(Some(&app_id));
        let pid = windows.first().map_or(0, |w| w.pid);
        let (display_name, version) = if let Some(path) = exe_path_for_pid(pid) {
            let (desc, ver) = exe_metadata(&path);
            (desc.unwrap_or_else(|| fallback_name(&app_id)), ver)
        } else {
            (fallback_name(&app_id), None)
        };
        let monitors = enumerate_monitors();
        let last_display = Self::pick_display(&windows, &monitors);
        Self { app_id, display_name, version, last_pid: pid as i32, last_display }
    }

    fn pick_display(
        windows: &[crate::win::windows::WindowEntry],
        monitors: &[crate::win::displays::MonitorRecord],
    ) -> DisplayInfo {
        // Spec §6.5: the monitor holding the centre of the largest window.
        let largest = windows.iter().max_by_key(|w| {
            i64::from(w.extended_px.width()) * i64::from(w.extended_px.height())
        });
        if let Some(w) = largest {
            if let Some(m) = monitor_for_pixel_rect(w.extended_px, monitors) {
                return m.to_display_info();
            }
        }
        monitors
            .iter()
            .find(|m| m.main)
            .or_else(|| monitors.first())
            .map(crate::win::displays::MonitorRecord::to_display_info)
            .unwrap_or(DisplayInfo {
                frame: rapp_host_core::geometry::Rect::new(0.0, 0.0, 1920.0, 1080.0),
                scale: 1.0,
            })
    }
}

impl TargetOps for AppTargetOps {
    fn alive(&mut self) -> bool {
        if !enumerate_windows(Some(&self.app_id)).is_empty() {
            return true;
        }
        any_process_with_app_id(&self.app_id)
    }

    fn name(&self) -> String {
        self.display_name.clone()
    }

    fn version(&self) -> Option<String> {
        self.version.clone()
    }

    fn pid(&self) -> i32 {
        enumerate_windows(Some(&self.app_id))
            .first()
            .map_or(self.last_pid, |w| w.pid as i32)
    }

    fn display(&mut self) -> DisplayInfo {
        let windows = enumerate_windows(Some(&self.app_id));
        if !windows.is_empty() {
            let monitors = enumerate_monitors();
            self.last_display = Self::pick_display(&windows, &monitors);
        }
        self.last_display
    }

    fn activate(&mut self) -> bool {
        let windows = enumerate_windows(Some(&self.app_id));
        let Some(first) = windows.first() else {
            // Every window was minimized meanwhile: restore the frontmost one before input goes to it.
            return restore_minimized(&self.app_id);
        };
        bring_to_front(HWND(first.hwnd as *mut std::ffi::c_void))
    }

    fn frontmost(&mut self) -> bool {
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return false;
        }
        resolve_window_owner(fg).is_some_and(|(_, id)| same_app(&id, &self.app_id))
    }
}

const INSTALLED_MAX: usize = 300;

/// Excludes system tools, uninstallers/updaters, shell helpers, and rApp's own binaries from `list-installed`.
fn is_ignored_installed(id: &str, name: &str) -> bool {
    let id = id.to_ascii_lowercase();
    if is_never_close(&id) || is_frame_host(&id) || id.starts_with("rapp") {
        return true;
    }
    const SKIP_EXES: &[&str] = &[
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "conhost.exe",
        "openconsole.exe",
        "msiexec.exe",
        "rundll32.exe",
        "regedit.exe",
        "mmc.exe",
        "control.exe",
        "wscript.exe",
        "cscript.exe",
        "setup.exe",
        "install.exe",
        "installer.exe",
        "update.exe",
        "updater.exe",
        "uninstall.exe",
        "uninst.exe",
        "unins000.exe",
        "unins001.exe",
        "hh.exe",
        "winhlp32.exe",
        "squirrel.exe",
    ];
    if SKIP_EXES.contains(&id.as_str())
        || id.starts_with("unins")
        || id.contains("uninstall")
        || id.contains("updater")
    {
        return true;
    }
    let low_name = name.to_ascii_lowercase();
    low_name.contains("uninstall")
        || name.contains("卸载")
        || low_name.contains("readme")
        || low_name.ends_with(" help")
        || low_name == "help"
        || name.contains("帮助")
        || low_name.contains("documentation")
        || low_name.contains("manual")
}

fn collect_start_menu_dir(dir: &Path, depth: usize, by_id: &mut HashMap<String, String>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_start_menu_dir(&path, depth + 1, by_id);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            let Some(target) = resolve_lnk_target(&path) else {
                continue;
            };
            let id = app_id(&target.to_string_lossy());
            if !valid_app_id(&id) || by_id.contains_key(&id) {
                continue;
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().trim().to_string())
                .unwrap_or_default();
            let name = if !stem.is_empty() {
                stem
            } else {
                let (desc, prod) = exe_metadata(&target.to_string_lossy());
                desc.or(prod)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| fallback_name(&id))
            };
            if is_ignored_installed(&id, &name) {
                continue;
            }
            by_id.insert(id, name);
        }
    }
}

fn collect_app_paths_in_root(root: HKEY, by_id: &mut HashMap<String, String>) {
    let subkey = to_wide_null(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths");
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), Some(0), KEY_READ, &mut hkey).is_err() }
    {
        return;
    }
    let mut index = 0u32;
    let mut name_buf = [0u16; 260];
    loop {
        let mut name_len = name_buf.len() as u32;
        let res = unsafe {
            RegEnumKeyExW(
                hkey,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            )
        };
        if res.is_err() {
            break;
        }
        index += 1;
        let sub = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let id = sub.to_ascii_lowercase();
        if !valid_app_id(&id) || by_id.contains_key(&id) {
            continue;
        }
        let Some(target) = query_app_paths_in_root(root, &sub) else {
            continue;
        };
        let (desc, prod) = exe_metadata(&target.to_string_lossy());
        let name = desc
            .or(prod)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| fallback_name(&id));
        if is_ignored_installed(&id, &name) {
            continue;
        }
        by_id.insert(id, name);
    }
    let _ = unsafe { RegCloseKey(hkey) };
}

/// Lists installed GUI applications discoverable via Start Menu shortcuts and Registry App Paths.
pub fn list_installed() -> Vec<SharedApp> {
    let mut by_id: HashMap<String, String> = HashMap::new();
    let mut roots = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(progdata) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(progdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    for root in roots {
        collect_start_menu_dir(&root, 0, &mut by_id);
    }
    collect_app_paths_in_root(HKEY_CURRENT_USER, &mut by_id);
    collect_app_paths_in_root(HKEY_LOCAL_MACHINE, &mut by_id);

    let mut apps: Vec<SharedApp> = by_id
        .into_iter()
        .map(|(app, name)| SharedApp { app, name })
        .collect();
    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.app.cmp(&b.app))
    });
    apps.truncate(INSTALLED_MAX);
    apps
}

/// CLI entrypoint for `rapp-host list-installed [--json]`.
pub fn run_list_installed(json_mode: bool) -> i32 {
    let apps = list_installed();
    if json_mode {
        let rows: Vec<serde_json::Value> = apps
            .into_iter()
            .map(|a| serde_json::json!({ "app": a.app, "name": a.name }))
            .collect();
        println!("{}", serde_json::json!({ "apps": rows }));
    } else {
        for a in apps {
            println!("{}\t{}", a.app, a.name);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_check_rejects_invalid_and_absent_apps_without_launching() {
        assert!(matches!(ensure_app_running_quiet("not-an-exe"), Err(OpenError::NotFound(_))));
        let missing = "rapp-nonexistent-probe-test-9f8e7d6c.exe";
        let err = ensure_app_running_quiet(missing).unwrap_err();
        assert_eq!(err, OpenError::Other(format!("{missing} is not running")));
    }

    #[test]
    fn ignored_installed_filters_uninstallers_system_and_rapp() {
        for (id, name) in [
            ("rapp-gui.exe", "rApp"),
            ("unins000.exe", "Foo"),
            ("foo.exe", "Uninstall Foo"),
            ("foo.exe", "卸载 Foo"),
            ("explorer.exe", "Explorer"),
            ("cmd.exe", "Command Prompt"),
        ] {
            assert!(is_ignored_installed(id, name), "should ignore {id} / {name}");
        }
        assert!(!is_ignored_installed("notepad.exe", "Notepad"));
        assert!(!is_ignored_installed("code.exe", "Visual Studio Code"));
    }

    #[test]
    fn list_installed_returns_valid_deduped_entries() {
        let apps = list_installed();
        assert!(apps.len() <= INSTALLED_MAX);
        let mut seen = std::collections::HashSet::new();
        for a in &apps {
            assert!(valid_app_id(&a.app), "invalid id: {}", a.app);
            assert!(!a.name.is_empty(), "empty name for {}", a.app);
            assert!(seen.insert(a.app.clone()), "duplicate id: {}", a.app);
            assert!(!is_ignored_installed(&a.app, &a.name), "ignored leaked: {} / {}", a.app, a.name);
        }
    }
}
