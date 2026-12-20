//! Windows updater bridge for `rapp-service`: `PipeSwitcher`, idle time (`GetLastInputInfo`),
//! process snapshot + pure `read_procs_win`, and GUI reopen (Plan G Task 6).

use std::collections::HashMap;
#[cfg(windows)]
use std::path::Path;

use crate::update::Procs;

/// Windows programs under `<install>` that never block an upgrade switch (spec §12.3).
/// `openconsole.exe` is ConPTY's host process spawned alongside `rapp-term.exe`.
const NEVER_BLOCK_WIN: [&str; 5] = [
    "rapp-term.exe",
    "openconsole.exe",
    "rapp-cli.exe",
    "rapp.exe",
    "rapp-svc.exe",
];

fn norm_win(s: &str) -> String {
    s.replace('/', "\\").to_ascii_lowercase()
}

fn basename_win(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Pure Windows analogue of `update::read_procs`.
/// `list` holds `(pid, ppid, full_image_path)` entries; `me` is this `rapp-service`'s pid;
/// `install` is `<install>` (the parent of `app-<version>\`).
/// Returns `None` if `me` does not appear under `install`.
pub fn read_procs_win(list: &[(u32, u32, String)], me: u32, install: &str) -> Option<Procs> {
    let mut prefix = norm_win(install);
    if !prefix.ends_with('\\') {
        prefix.push('\\');
    }

    let entries: Vec<(u32, u32, String)> = list
        .iter()
        .map(|(pid, ppid, img)| (*pid, *ppid, norm_win(img)))
        .collect();

    if !entries
        .iter()
        .any(|(pid, _, img)| *pid == me && img.starts_with(&prefix))
    {
        return None;
    }

    let parent: HashMap<u32, u32> = entries
        .iter()
        .map(|(pid, ppid, _)| (*pid, *ppid))
        .collect();
    let guis: Vec<u32> = entries
        .iter()
        .filter(|(_, _, img)| img.starts_with(&prefix) && basename_win(img) == "rapp-gui.exe")
        .map(|(pid, _, _)| *pid)
        .collect();

    let under_gui = |mut pid: u32| {
        for _ in 0..8 {
            if guis.contains(&pid) {
                return true;
            }
            match parent.get(&pid) {
                Some(&pp) if pp > 0 && pp != pid => pid = pp,
                _ => return false,
            }
        }
        false
    };

    let svc_pid: Option<u32> = parent.get(&me).copied().filter(|pp| {
        entries.iter().any(|(pid, _, img)| {
            *pid == *pp && img.starts_with(&prefix) && basename_win(img) == "rapp-svc.exe"
        })
    });

    let mut p = Procs {
        blocking: false,
        gui: false,
        stray: false,
    };
    for (pid, ppid, img) in &entries {
        if *pid == me || *ppid == me || !img.starts_with(&prefix) {
            continue;
        }
        let name = basename_win(img);
        if NEVER_BLOCK_WIN.contains(&name) {
            continue;
        }
        // `rapp-host.exe` started by our supervisor `rapp-svc.exe` (e.g. `secure-helper` or
        // prelogin host) is terminated by `take-over` alongside the old service.
        if name == "rapp-host.exe" && svc_pid == Some(*ppid) {
            continue;
        }
        let is_gui = name == "rapp-gui.exe";
        p.blocking = true;
        p.gui |= is_gui;
        p.stray |= !under_gui(*pid);
    }
    Some(p)
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    use std::time::Duration;

    use rapp_svc_windows::client;
    use rapp_svc_windows::layout::pipe_name;
    use rapp_svc_windows::proto::{Mode, Request};
    use rapp_update::said;
    use serde_json::json;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, CREATE_BREAKAWAY_FROM_JOB,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    use crate::{SvcUpdate, Switcher};

    /// 「无法确定 rapp-svc 管道」, with its code.
    fn no_pipe() -> String {
        said::say("upd_no_pipe", json!({}), "无法确定 rapp-svc 管道")
    }

    /// 「<what> 失败」: rapp-svc refused without words of its own.
    fn cmd_failed(what: &str) -> String {
        said::say("upd_cmd_failed", json!({"what": what}), format!("{what} 失败"))
    }

    /// `Switcher` talking to `rapp-svc` over its local named pipe (system or user mode).
    pub struct PipeSwitcher {
        mode: Mode,
    }

    impl PipeSwitcher {
        pub fn new(system_mode: bool) -> Self {
            Self {
                mode: if system_mode { Mode::System } else { Mode::User },
            }
        }

        fn pipe(&self) -> Option<String> {
            match self.mode {
                Mode::System => Some(pipe_name(Mode::System, "")),
                Mode::User => {
                    let sid = rapp_net::win::current_user_sid().ok()?;
                    Some(pipe_name(Mode::User, &sid))
                }
            }
        }
    }

    impl Switcher for PipeSwitcher {
        fn status(&self) -> Option<SvcUpdate> {
            let pipe = self.pipe()?;
            let resp = client::request(&pipe, &Request::Status, Duration::from_secs(3)).ok()?;
            if !resp.ok {
                return None;
            }
            let st = resp.status?;
            let update = st.update.map(|u| {
                // rapp-svc's words come with their codes; remember them for the status's `error_codes`.
                if let Some(e) = u.error.as_deref() {
                    said::note(e, u.error_codes.clone());
                }
                (
                    u.version,
                    u.phase.as_str(),
                    u.progress,
                    u.error,
                    u.needs_confirm,
                )
            });
            Some(SvcUpdate {
                update,
                previous: st.previous,
                update_url: st.update_url,
                version: st.version,
            })
        }

        fn fetch(&self, version: &str) -> Result<(), String> {
            self.fetch_with_proxy(version, None)
        }

        fn fetch_with_proxy(&self, version: &str, proxy: Option<&str>) -> Result<(), String> {
            let pipe = self.pipe().ok_or_else(no_pipe)?;
            let resp = client::request(
                &pipe,
                &Request::FetchUpdate {
                    version: version.to_string(),
                    proxy: proxy.map(String::from),
                },
                Duration::from_secs(10),
            )
            .map_err(|e| e.to_string())?;
            if resp.ok {
                Ok(())
            } else {
                Err(resp.error.unwrap_or_else(|| cmd_failed("fetch-update")))
            }
        }

        fn apply(&self, version: &str, confirm: bool) -> Result<(), String> {
            let pipe = self.pipe().ok_or_else(no_pipe)?;
            let resp = client::request(
                &pipe,
                &Request::ApplyUpdate {
                    version: version.to_string(),
                    confirm,
                },
                Duration::from_secs(10),
            )
            .map_err(|e| e.to_string())?;
            if resp.ok {
                Ok(())
            } else {
                Err(resp.error.unwrap_or_else(|| cmd_failed("apply-update")))
            }
        }

        fn rollback(&self) -> Result<(), String> {
            let pipe = self.pipe().ok_or_else(no_pipe)?;
            let resp = client::request(&pipe, &Request::Rollback, Duration::from_secs(10))
                .map_err(|e| e.to_string())?;
            if resp.ok {
                Ok(())
            } else {
                Err(resp.error.unwrap_or_else(|| cmd_failed("rollback")))
            }
        }
    }

    /// Time elapsed since the last local keyboard or mouse input (`GetLastInputInfo`).
    pub fn idle() -> Option<Duration> {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info.cbSize` is set to the exact struct size.
        if unsafe { GetLastInputInfo(&mut info) } == 0 {
            return None;
        }
        let now = unsafe { GetTickCount() };
        let elapsed_ms = now.wrapping_sub(info.dwTime);
        Some(Duration::from_millis(u64::from(elapsed_ms)))
    }

    fn image_of(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = vec![0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            if ok == 0 || len == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    pub fn snapshot_procs() -> Option<Vec<(u32, u32, String)>> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return None;
            }
            let mut pe: PROCESSENTRY32W = std::mem::zeroed();
            pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut out = Vec::new();
            if Process32FirstW(snap, &mut pe) != 0 {
                loop {
                    if let Some(img) = image_of(pe.th32ProcessID) {
                        out.push((pe.th32ProcessID, pe.th32ParentProcessID, img));
                    }
                    if Process32NextW(snap, &mut pe) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
            Some(out)
        }
    }

    pub fn procs_for(install: &Path) -> Option<Procs> {
        let list = snapshot_procs()?;
        read_procs_win(&list, std::process::id(), &install.to_string_lossy())
    }

    /// Reopens the running version's `rapp-gui.exe` detached from the supervisor job object.
    pub fn reopen_gui(version_dir: &Path) {
        let gui = version_dir.join("rapp-gui.exe");
        if !gui.is_file() {
            return;
        }
        let try_spawn = |breakaway: bool| {
            let mut cmd = rapp_net::proc::command(&gui);
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if breakaway {
                cmd.creation_flags(CREATE_BREAKAWAY_FROM_JOB);
            }
            cmd.spawn()
        };
        if let Err(e) = try_spawn(true) {
            if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                let _ = try_spawn(false);
            }
        }
    }
}

#[cfg(windows)]
pub use win_impl::{idle, procs_for, reopen_gui, snapshot_procs, PipeSwitcher};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_procs_win_table() {
        let install = r"C:\Program Files\rapp";
        let base = vec![
            (10, 5, format!(r"{install}\app-0.16.0\rapp-service.exe")),
            (11, 10, format!(r"{install}\app-0.16.0\rapp-host.exe")),
            (5, 1, format!(r"{install}\app-0.16.0\rapp-svc.exe")),
        ];

        // 1. Only rapp-term.exe, OpenConsole.exe, bin\rapp.exe, rapp-cli.exe, supervisor's
        //    rapp-host.exe (secure-helper), and outside processes -> nothing blocking.
        let mut quiet = base.clone();
        quiet.push((20, 1, format!(r"{install}\app-0.16.0\rapp-term.exe")));
        quiet.push((24, 20, format!(r"{install}\app-0.16.0\OpenConsole.exe")));
        quiet.push((25, 5, format!(r"{install}\app-0.16.0\rapp-host.exe")));
        quiet.push((21, 1, format!(r"{install}\bin\rapp.exe")));
        quiet.push((22, 1, format!(r"{install}\app-0.16.0\rapp-cli.exe")));
        quiet.push((23, 1, r"C:\Windows\System32\notepad.exe".into()));
        assert_eq!(
            read_procs_win(&quiet, 10, install),
            Some(Procs {
                blocking: false,
                gui: false,
                stray: false
            })
        );

        // 2. GUI open (and hub under GUI) -> gui=true, stray=false.
        let mut with_gui = base.clone();
        with_gui.push((30, 1, format!(r"{install}\app-0.16.0\rapp-gui.exe")));
        with_gui.push((31, 30, format!(r"{install}\app-0.16.0\rapp-hub.exe")));
        with_gui.push((32, 31, format!(r"{install}\app-0.16.0\rapp-session.exe")));
        assert_eq!(
            read_procs_win(&with_gui, 10, install),
            Some(Procs {
                blocking: true,
                gui: true,
                stray: false
            })
        );

        // 3. rapp-hub.exe NOT under a GUI -> stray=true.
        let mut stray_hub = base.clone();
        stray_hub.push((40, 1, format!(r"{install}\app-0.16.0\rapp-hub.exe")));
        assert_eq!(
            read_procs_win(&stray_hub, 10, install),
            Some(Procs {
                blocking: true,
                gui: false,
                stray: true
            })
        );

        // 4. Case-insensitive matching & missing `me` -> None.
        assert_eq!(read_procs_win(&base, 999, install), None);
        assert_eq!(
            read_procs_win(&quiet, 10, r"c:\program files\rapp\"),
            Some(Procs {
                blocking: false,
                gui: false,
                stray: false
            })
        );
    }
}
