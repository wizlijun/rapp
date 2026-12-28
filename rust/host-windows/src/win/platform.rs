//! `WindowsPlatform` implementing `rapp_host_core::platform::Platform` (Tasks 3–10).

use std::path::PathBuf;
use std::sync::Arc;

use rapp_host_core::cli::SharedApp;
use rapp_host_core::desktop::{desktop_title, DesktopDisplay};
use rapp_host_core::geometry::Rect;
use rapp_host_core::platform::{LockOps, OpenError, Parts, Permissions, Platform, Target};
use rapp_svc_windows::peer::SYSTEM_SID;
use rapp_svc_windows::proto::Request;
use windows::Win32::System::Shutdown::LockWorkStation;

use crate::helper::client::HelperSlot;
use crate::helper::policy::wants_helper;
use crate::win::apps::{
    ensure_app_running, ensure_app_running_quiet, list_applications, AppTargetOps, DesktopTargetOps,
};
use crate::win::capture::{AppCapture, DesktopCapture};
use crate::win::clipboard::WinClipboardOps;
use crate::win::displays::{
    check_permissions, computer_name, data_root, enumerate_monitors, find_monitor,
};
use crate::win::ime::WinInputSourceOps;
use crate::win::input::WinInputOps;
use crate::win::lock::WinLockOps;
use crate::win::ocr::WinOcrReader;
use crate::win::svc::{self, Resident};
use crate::win::uia::WinControlOps;
use crate::win::windows::{enumerate_windows, WinWindowOps};

fn running_as_system() -> bool {
    rapp_net::win::current_user_sid().is_ok_and(|s| s == SYSTEM_SID)
}

/// Windows platform implementation for `host-core` (user mode, system mode, and prelogin SYSTEM).
pub struct WindowsPlatform {
    helper: Option<Arc<HelperSlot>>,
}

impl WindowsPlatform {
    pub fn new() -> Self {
        // Under the system service, route capture, input and unlock through `secure-helper`:
        // the owner's worker and the prelogin worker (SYSTEM) alike. The lock and login screens
        // are on the secure `Winlogon` desktop, which a process on `winsta0\default` cannot see or
        // type into, SYSTEM or not; the helper follows the input desktop (spec §7.6).
        let helper = if wants_helper(svc::resident(), running_as_system()) {
            Some(Arc::new(HelperSlot::system()))
        } else {
            None
        };
        Self { helper }
    }

    fn open_app_parts(
        &self,
        app_id: &str,
        text: Option<Box<dyn rapp_host_core::state::detectors::TextReader>>,
    ) -> Parts {
        let target_ops = AppTargetOps::new(app_id.to_string());
        Parts {
            target: Box::new(target_ops),
            windows: Box::new(WinWindowOps::with_helper(
                Some(app_id.to_string()),
                self.helper.clone(),
            )),
            capture: Box::new(AppCapture::with_helper(
                app_id.to_string(),
                self.helper.clone(),
            )),
            input: Box::new(WinInputOps::with_helper(self.helper.clone())),
            input_source: Box::new(WinInputSourceOps::new()),
            clipboard: Box::new(WinClipboardOps::new()),
            controls: Box::new(WinControlOps::with_helper(
                Some(app_id.to_string()),
                self.helper.clone(),
            )),
            text,
            lock: Box::new(WinLockOps::with_helper(self.helper.clone())),
        }
    }
}

impl Default for WindowsPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl Platform for WindowsPlatform {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn computer_name(&self) -> String {
        computer_name()
    }

    fn data_root(&self) -> PathBuf {
        data_root()
    }

    fn permissions(&self) -> Permissions {
        check_permissions()
    }

    fn displays(&self) -> Vec<DesktopDisplay> {
        enumerate_monitors()
            .iter()
            .map(crate::win::displays::MonitorRecord::to_desktop_display)
            .collect()
    }

    fn applications(&self) -> Result<Vec<SharedApp>, String> {
        Ok(list_applications())
    }

    fn lock(&self) -> Box<dyn LockOps> {
        Box::new(WinLockOps::with_helper(self.helper.clone()))
    }

    fn locked_app_windows(&self, app: &str) -> Option<Vec<Rect>> {
        let wins = enumerate_windows(Some(app));
        if wins.is_empty() {
            None
        } else {
            Some(wins.into_iter().map(|w| w.rect_pt).collect())
        }
    }

    fn open(&self, target: &Target) -> Result<Parts, OpenError> {
        if let Some(err) = check_permissions().error {
            if err == OpenError::SessionDisconnected && svc::resident() == Resident::System {
                match svc::ask(&Request::Reattach) {
                    Ok(resp) if resp.ok => {
                        // Plan F Task 6: call LockWorkStation BEFORE anything else after reattach.
                        let _ = unsafe { LockWorkStation() };
                        if let Some(err2) = check_permissions().error {
                            return Err(err2);
                        }
                    }
                    Ok(resp) if resp.error.as_deref() == Some("other user") => {
                        return Err(OpenError::OtherUser);
                    }
                    _ => return Err(OpenError::SessionDisconnected),
                }
            } else {
                return Err(err);
            }
        }
        let text = WinOcrReader::try_new()
            .map(|r| Box::new(r) as Box<dyn rapp_host_core::state::detectors::TextReader>);

        match target {
            Target::Desktop(display_id) => {
                let monitors = enumerate_monitors();
                let mon = match display_id {
                    Some(id) => find_monitor(Some(*id))
                        .ok_or_else(|| OpenError::Other(format!("display {id} not found")))?,
                    None => find_monitor(None).ok_or(OpenError::NoDisplay)?,
                };
                let index = monitors
                    .iter()
                    .position(|m| m.id == mon.id)
                    .map_or(1, |i| i as i64 + 1);
                let title = desktop_title(&computer_name(), index);
                let capture = DesktopCapture::open_with_helper(mon.id, self.helper.clone())
                    .map_err(OpenError::Other)?;
                Ok(Parts {
                    target: Box::new(DesktopTargetOps::new(mon.id, title, mon.to_display_info())),
                    windows: Box::new(WinWindowOps::with_helper(None, self.helper.clone())),
                    capture: Box::new(capture),
                    input: Box::new(WinInputOps::with_helper(self.helper.clone())),
                    input_source: Box::new(WinInputSourceOps::new()),
                    clipboard: Box::new(WinClipboardOps::new()),
                    controls: Box::new(WinControlOps::with_helper(None, self.helper.clone())),
                    text,
                    lock: Box::new(WinLockOps::with_helper(self.helper.clone())),
                })
            }
            Target::App(app_id) => {
                ensure_app_running(app_id)?;
                Ok(self.open_app_parts(app_id, text))
            }
        }
    }

    fn open_quiet(&self, target: &Target) -> Result<Parts, OpenError> {
        // Never reattach a disconnected session or disturb the workstation during a quiet probe.
        if let Some(err) = check_permissions().error {
            return Err(err);
        }
        match target {
            Target::App(app_id) => {
                ensure_app_running_quiet(app_id)?;
                let text = WinOcrReader::try_new()
                    .map(|r| Box::new(r) as Box<dyn rapp_host_core::state::detectors::TextReader>);
                Ok(self.open_app_parts(app_id, text))
            }
            Target::Desktop(_) => Err(OpenError::Other("quiet open is only for apps".to_string())),
        }
    }
}
