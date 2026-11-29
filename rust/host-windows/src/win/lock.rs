//! Screen lock detection, `LockWorkStation`, secure-desktop detection, and `stay_awake` (Task 10, Probe H4).

use std::ffi::c_void;
use std::sync::mpsc::{channel, Sender};

use rapp_host_core::platform::LockOps;
use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW,
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_ACCESS_FLAGS,
    DESKTOP_CONTROL_FLAGS, UOI_NAME,
};
use windows::Win32::System::Shutdown::LockWorkStation;

use crate::win::displays::utf16_slice_to_string;

const DESKTOP_READOBJECTS: u32 = 0x0001;

/// Queries `WTSSessionInfoEx` to check whether our session is currently locked (`WTS_SESSIONSTATE_LOCK`).
pub fn is_locked() -> bool {
    let mut ptr: windows::core::PWSTR = windows::core::PWSTR::null();
    let mut bytes: u32 = 0;
    let ok = unsafe {
        WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut ptr,
            &mut bytes,
        )
        .is_ok()
    };
    if !ok || ptr.0.is_null() {
        return false;
    }
    let locked = if (bytes as usize) >= std::mem::size_of::<WTSINFOEXW>() {
        let info = unsafe { &*(ptr.0 as *const WTSINFOEXW) };
        if info.Level == 1 {
            let flags = unsafe { info.Data.WTSInfoExLevel1.SessionFlags };
            flags == WTS_SESSIONSTATE_LOCK as i32
        } else {
            false
        }
    } else {
        false
    };
    unsafe { WTSFreeMemory(ptr.0.cast::<c_void>()) };
    locked
}

/// True when the active input desktop is accessible and named `"Default"`.
pub fn input_desktop_is_default() -> bool {
    let Ok(hdesk) = (unsafe {
        OpenInputDesktop(
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ACCESS_FLAGS(DESKTOP_READOBJECTS),
        )
    }) else {
        return false;
    };
    let mut buf = [0u16; 128];
    let mut needed: u32 = 0;
    let ok = unsafe {
        GetUserObjectInformationW(
            windows::Win32::Foundation::HANDLE(hdesk.0),
            UOI_NAME,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            (buf.len() * 2) as u32,
            Some(&mut needed),
        )
        .is_ok()
    };
    let _ = unsafe { CloseDesktop(hdesk) };
    ok && utf16_slice_to_string(&buf).eq_ignore_ascii_case("Default")
}

/// True when the user switched to a secure desktop (UAC prompt, Ctrl+Alt+Del) while NOT locked.
pub fn is_secure_desktop_not_locked() -> bool {
    !is_locked() && !input_desktop_is_default()
}

/// Dedicated power-assertion thread so `SetThreadExecutionState` stays tied to a thread that lives
/// for the lifetime of the `WinLockOps` handle.
struct AwakeHold {
    tx: Sender<bool>,
}

impl AwakeHold {
    fn new() -> Option<Self> {
        let (tx, rx) = channel::<bool>();
        let (ready_tx, ready_rx) = channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("rapp-host awake".into())
            .spawn(move || {
                let res = unsafe {
                    SetThreadExecutionState(
                        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED,
                    )
                };
                if res.0 == 0 {
                    let _ = ready_tx.send(Err("SetThreadExecutionState failed".to_string()));
                    return;
                }
                let _ = ready_tx.send(Ok(()));
                while let Ok(keep) = rx.recv() {
                    if !keep {
                        break;
                    }
                }
                let _ = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            })
            .ok()?;
        match ready_rx.recv() {
            Ok(Ok(())) => Some(Self { tx }),
            _ => None,
        }
    }
}

impl Drop for AwakeHold {
    fn drop(&mut self) {
        let _ = self.tx.send(false);
    }
}

/// User-mode `LockOps` implementation (Task 10).
pub struct WinLockOps {
    awake: Option<AwakeHold>,
}

impl WinLockOps {
    pub fn new() -> Self {
        Self { awake: None }
    }
}

impl Default for WinLockOps {
    fn default() -> Self {
        Self::new()
    }
}

impl LockOps for WinLockOps {
    fn locked(&mut self) -> bool {
        is_locked()
    }

    fn lock(&mut self) -> Option<String> {
        match unsafe { LockWorkStation() } {
            Ok(()) => None,
            Err(e) => Some(format!("LockWorkStation failed: {e}")),
        }
    }

    fn can_unlock(&self) -> bool {
        // User mode has no secure-desktop helper (phase F adds system mode).
        false
    }

    fn wake(&mut self) {}

    fn type_units(&mut self, _units: &[u16]) {}

    fn press_return(&mut self) {}

    fn stay_awake(&mut self, on: bool) -> Option<String> {
        if on {
            if self.awake.is_some() {
                return None;
            }
            match AwakeHold::new() {
                Some(hold) => {
                    self.awake = Some(hold);
                    None
                }
                None => Some("SetThreadExecutionState failed".to_string()),
            }
        } else {
            self.awake = None;
            None
        }
    }
}
