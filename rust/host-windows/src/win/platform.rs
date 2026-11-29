//! `WindowsPlatform` implementing `rapp_host_core::platform::Platform` (Tasks 3–10).

use std::path::PathBuf;

use rapp_host_core::cli::SharedApp;
use rapp_host_core::desktop::{desktop_title, DesktopDisplay};
use rapp_host_core::geometry::Rect;
use rapp_host_core::platform::{LockOps, OpenError, Parts, Permissions, Platform, Target};

use crate::win::apps::{
    ensure_app_running, list_applications, AppTargetOps, DesktopTargetOps,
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
use crate::win::uia::WinControlOps;
use crate::win::windows::{enumerate_windows, WinWindowOps};

/// User-mode Windows platform implementation for `host-core`.
pub struct WindowsPlatform;

impl WindowsPlatform {
    pub fn new() -> Self {
        Self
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
        Box::new(WinLockOps::new())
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
            return Err(err);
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
                let capture = DesktopCapture::open(mon.id).map_err(OpenError::Other)?;
                Ok(Parts {
                    target: Box::new(DesktopTargetOps::new(mon.id, title, mon.to_display_info())),
                    windows: Box::new(WinWindowOps::new(None)),
                    capture: Box::new(capture),
                    input: Box::new(WinInputOps::new()),
                    input_source: Box::new(WinInputSourceOps::new()),
                    clipboard: Box::new(WinClipboardOps::new()),
                    controls: Box::new(WinControlOps::new(None)),
                    text,
                    lock: Box::new(WinLockOps::new()),
                })
            }
            Target::App(app_id) => {
                ensure_app_running(app_id)?;
                let target_ops = AppTargetOps::new(app_id.clone());
                Ok(Parts {
                    target: Box::new(target_ops),
                    windows: Box::new(WinWindowOps::new(Some(app_id.clone()))),
                    capture: Box::new(AppCapture::new(app_id.clone())),
                    input: Box::new(WinInputOps::new()),
                    input_source: Box::new(WinInputSourceOps::new()),
                    clipboard: Box::new(WinClipboardOps::new()),
                    controls: Box::new(WinControlOps::new(Some(app_id.clone()))),
                    text,
                    lock: Box::new(WinLockOps::new()),
                })
            }
        }
    }
}
