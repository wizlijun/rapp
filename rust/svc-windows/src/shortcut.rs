//! Start-menu `.lnk` shortcut creation and removal (spec §12.2, Plan G Decision 2, Plan H Task 3).
//!
//! This is the ONLY file in `rust/svc-windows` that uses the `windows` crate
//! (`Win32_Foundation`, `Win32_System_Com`, `Win32_UI_Shell`, `Win32_UI_Shell_PropertiesSystem`
//! for `IShellLinkW` + `IPropertyStore` + `IPersistFile`).

use std::io;
use std::path::{Path, PathBuf};

use windows::core::{GUID, HSTRING, Interface, PCWSTR};
use windows::Win32::Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

/// Taskbar AppUserModel.ID shared with the main `rapp-gui.exe` window (`main.cpp`
/// `SetCurrentProcessExplicitAppUserModelID`). Connection manager (`--cm`) uses
/// `com.rapp.gui.cm` so it stays out of the pinned taskbar group.
pub const APP_USER_MODEL_ID: &str = "com.rapp.gui";

/// `PKEY_AppUserModel_ID` = `{9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5`.
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C_2855_9F79_4B39_A8D0_E1D4_2DE1_D5F3),
    pid: 5,
};

/// Returns the Start Menu `.lnk` path for all-users (system mode) or current-user (user mode).
pub fn shortcut_path(all_users: bool) -> PathBuf {
    if all_users {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("rApp.lnk")
    } else {
        let base = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var_os("USERPROFILE")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default"));
                home.join("AppData").join("Roaming")
            });
        base.join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("rApp.lnk")
    }
}

/// Creates or updates a `.lnk` file at `lnk_path` pointing at `target` with icon from `icon`.
pub fn create_at(lnk_path: &Path, target: &Path, icon: &Path) -> io::Result<()> {
    if let Some(parent) = lnk_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // SAFETY: initializes COM STA on this thread and balances `CoUninitialize` if initialized here.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let need_uninit = hr == S_OK || hr == S_FALSE;
    if hr != S_OK && hr != S_FALSE && hr != RPC_E_CHANGED_MODE {
        return Err(io::Error::other(format!("CoInitializeEx failed: {hr:?}")));
    }

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: balances `CoInitializeEx` on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }
    let _guard = ComGuard(need_uninit);

    let target_h = HSTRING::from(target.as_os_str());
    let icon_h = HSTRING::from(icon.as_os_str());
    let desc_h = HSTRING::from("rApp");
    let workdir_h = target
        .parent()
        .map(|p| HSTRING::from(p.as_os_str()))
        .unwrap_or_default();
    let lnk_h = HSTRING::from(lnk_path.as_os_str());

    // SAFETY: standard COM `ShellLink` -> `IShellLinkW` -> `IPersistFile::Save`.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| io::Error::other(format!("CoCreateInstance(ShellLink): {e}")))?;
        link.SetPath(PCWSTR(target_h.as_ptr()))
            .map_err(|e| io::Error::other(format!("IShellLinkW::SetPath: {e}")))?;
        link.SetIconLocation(PCWSTR(icon_h.as_ptr()), 0)
            .map_err(|e| io::Error::other(format!("IShellLinkW::SetIconLocation: {e}")))?;
        link.SetDescription(PCWSTR(desc_h.as_ptr()))
            .map_err(|e| io::Error::other(format!("IShellLinkW::SetDescription: {e}")))?;
        if !workdir_h.is_empty() {
            let _ = link.SetWorkingDirectory(PCWSTR(workdir_h.as_ptr()));
        }
        let store: IPropertyStore = link
            .cast()
            .map_err(|e| io::Error::other(format!("QueryInterface(IPropertyStore): {e}")))?;
        let prop = PROPVARIANT::from(APP_USER_MODEL_ID);
        store
            .SetValue(&PKEY_APP_USER_MODEL_ID, &prop)
            .map_err(|e| io::Error::other(format!("IPropertyStore::SetValue(AppUserModel.ID): {e}")))?;
        store
            .Commit()
            .map_err(|e| io::Error::other(format!("IPropertyStore::Commit: {e}")))?;
        let persist: IPersistFile = link
            .cast()
            .map_err(|e| io::Error::other(format!("QueryInterface(IPersistFile): {e}")))?;
        persist
            .Save(PCWSTR(lnk_h.as_ptr()), true)
            .map_err(|e| io::Error::other(format!("IPersistFile::Save: {e}")))?;
    }
    Ok(())
}

/// Reads `System.AppUserModel.ID` from an existing `.lnk` file.
pub fn read_app_id(lnk_path: &Path) -> io::Result<Option<String>> {
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let need_uninit = hr == S_OK || hr == S_FALSE;
    if hr != S_OK && hr != S_FALSE && hr != RPC_E_CHANGED_MODE {
        return Err(io::Error::other(format!("CoInitializeEx failed: {hr:?}")));
    }

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }
    let _guard = ComGuard(need_uninit);

    let lnk_h = HSTRING::from(lnk_path.as_os_str());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| io::Error::other(format!("CoCreateInstance(ShellLink): {e}")))?;
        let persist: IPersistFile = link
            .cast()
            .map_err(|e| io::Error::other(format!("QueryInterface(IPersistFile): {e}")))?;
        persist
            .Load(PCWSTR(lnk_h.as_ptr()), STGM(0))
            .map_err(|e| io::Error::other(format!("IPersistFile::Load: {e}")))?;
        let store: IPropertyStore = link
            .cast()
            .map_err(|e| io::Error::other(format!("QueryInterface(IPropertyStore): {e}")))?;
        let prop = store
            .GetValue(&PKEY_APP_USER_MODEL_ID)
            .map_err(|e| io::Error::other(format!("IPropertyStore::GetValue(AppUserModel.ID): {e}")))?;
        if prop.is_empty() {
            return Ok(None);
        }
        let s = prop.to_string();
        Ok((!s.is_empty()).then_some(s))
    }
}

pub fn set(all_users: bool, target: &Path, icon: &Path) -> io::Result<()> {
    create_at(&shortcut_path(all_users), target, icon)
}

pub fn remove(all_users: bool) -> io::Result<()> {
    let p = shortcut_path(all_users);
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn exists(all_users: bool) -> bool {
    shortcut_path(all_users).is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_removes_real_shortcut_in_tempdir() {
        let d = tempfile::tempdir().unwrap();
        let lnk = d.path().join("rApp.lnk");
        let target = d.path().join("rapp.exe");
        let icon = d.path().join("rapp-gui.exe");
        create_at(&lnk, &target, &icon).unwrap();
        assert!(lnk.is_file());
        assert!(std::fs::metadata(&lnk).unwrap().len() > 64);
        assert_eq!(read_app_id(&lnk).unwrap().as_deref(), Some(APP_USER_MODEL_ID));
        std::fs::remove_file(&lnk).unwrap();
        assert!(!lnk.exists());
    }
}
