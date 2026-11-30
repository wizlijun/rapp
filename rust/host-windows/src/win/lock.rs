//! Screen lock detection, `LockWorkStation`, secure-desktop detection, and `stay_awake` (Task 10, Probe H4).

use std::ffi::c_void;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rapp_host_core::platform::LockOps;
use rapp_svc_windows::proto::Request;
use windows::core::PCWSTR;
use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    KEY_WOW64_64KEY, REG_DWORD, REG_VALUE_TYPE,
};
use windows::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW,
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_ACCESS_FLAGS,
    DESKTOP_CONTROL_FLAGS, UOI_NAME,
};

use crate::helper::client::HelperSlot;
use crate::helper::proto::ToHelper;
use crate::win::displays::{find_monitor, utf16_slice_to_string};
use crate::win::svc;

const DESKTOP_READOBJECTS: u32 = 0x0001;
const MAC_RETURN_KEY: u16 = 0x24;

/// True on Windows Server / hardened machines where Ctrl+Alt+Del is required on the lock screen
/// (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System\DisableCAD == 0`).
pub fn cad_required_on_lock() -> bool {
    let sub: Vec<u16> = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let val: Vec<u16> = "DisableCAD".encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sub.as_ptr()),
            Some(0),
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        )
        .is_err()
    } {
        return false;
    }
    let mut kind = REG_VALUE_TYPE::default();
    let mut data: u32 = 1;
    let mut size: u32 = 4;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val.as_ptr()),
            None,
            Some(&mut kind),
            Some((&mut data as *mut u32).cast::<u8>()),
            Some(&mut size),
        )
        .is_ok()
    };
    let _ = unsafe { RegCloseKey(hkey) };
    ok && kind == REG_DWORD && data == 0
}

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

/// Runs `rapp-host stay-awake [--json]`: holds the display and system awake on this thread
/// via `SetThreadExecutionState` until stdin closes (EOF), then releases the hold and exits 0.
pub fn run_stay_awake(json: bool) -> i32 {
    use std::io::{self, Read, Write};

    let res = unsafe {
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)
    };
    if res.0 == 0 {
        let reason = "SetThreadExecutionState failed";
        let mut out = io::stdout().lock();
        if json {
            let _ = writeln!(out, r#"{{"ok":false,"error":"{reason}"}}"#);
            let _ = writeln!(out, r#"{{"event":"exit","code":1,"reason":"{reason}"}}"#);
        } else {
            let _ = writeln!(out, "stay-awake: {reason}");
        }
        let _ = out.flush();
        eprintln!("{reason}");
        return rapp_host_core::cli::exit_code::RUNTIME;
    }

    {
        let mut out = io::stdout().lock();
        if json {
            let _ = writeln!(out, r#"{{"ok":true}}"#);
        } else {
            let _ = writeln!(out, "staying awake");
        }
        let _ = out.flush();
    }

    let mut stdin = io::stdin().lock();
    let mut buf = [0u8; 256];
    while matches!(stdin.read(&mut buf), Ok(n) if n > 0) {}

    let _ = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    rapp_host_core::cli::exit_code::OK
}

/// `LockOps` implementation: user mode (`helper: None`) cannot unlock; system mode unlocks
/// through `secure-helper` without logging or replaying passwords on pipe failure.
pub struct WinLockOps {
    helper: Option<Arc<HelperSlot>>,
    pipe_broke_mid_unlock: bool,
    awake: Option<AwakeHold>,
}

impl WinLockOps {
    pub fn new() -> Self {
        Self::with_helper(None)
    }

    pub fn with_helper(helper: Option<Arc<HelperSlot>>) -> Self {
        Self { helper, pipe_broke_mid_unlock: false, awake: None }
    }
}

impl Default for WinLockOps {
    fn default() -> Self {
        Self::new()
    }
}

impl LockOps for WinLockOps {
    fn locked(&mut self) -> bool {
        if self.pipe_broke_mid_unlock {
            // Review Focus 4: report "still locked" when the helper died mid-unlock.
            return true;
        }
        is_locked()
    }

    fn lock(&mut self) -> Option<String> {
        match unsafe { LockWorkStation() } {
            Ok(()) => None,
            Err(e) => Some(format!("LockWorkStation failed: {e}")),
        }
    }

    fn can_unlock(&self) -> bool {
        let Some(ref slot) = self.helper else {
            return false;
        };
        slot.is_connected() || slot.get_or_connect().is_some()
    }

    fn wake(&mut self) {
        self.pipe_broke_mid_unlock = false;
        let Some(ref slot) = self.helper else {
            return;
        };
        let Some(client) = slot.get_or_connect() else {
            self.pipe_broke_mid_unlock = true;
            return;
        };
        if cad_required_on_lock() {
            let disp = find_monitor(None).map_or(1, |m| m.id);
            let before_seq = client.latest_seq(disp);
            let _ = svc::ask(&Request::Sas);
            // Wait up to 3 s for the lock screen frame to advance after SAS.
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline && client.is_alive() {
                if client.latest_seq(disp) > before_seq {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if client.send(&ToHelper::Wake).is_err() {
            self.pipe_broke_mid_unlock = true;
        }
    }

    fn type_units(&mut self, units: &[u16]) {
        if units.is_empty() || self.pipe_broke_mid_unlock {
            return;
        }
        let Some(ref slot) = self.helper else {
            return;
        };
        // Never reconnect or retry mid-unlock: use only the currently connected helper.
        let Some(client) = slot.get() else {
            self.pipe_broke_mid_unlock = true;
            return;
        };
        let mut msg = ToHelper::Text { units: units.to_vec() };
        let res = client.send(&msg);
        if let ToHelper::Text { ref mut units } = msg {
            units.fill(0);
        }
        if res.is_err() {
            self.pipe_broke_mid_unlock = true;
        }
    }

    fn press_return(&mut self) {
        if self.pipe_broke_mid_unlock {
            return;
        }
        let Some(ref slot) = self.helper else {
            return;
        };
        let Some(client) = slot.get() else {
            self.pipe_broke_mid_unlock = true;
            return;
        };
        let down = client.send(&ToHelper::Key { code: MAC_RETURN_KEY, down: true, flags: 0 });
        let up = client.send(&ToHelper::Key { code: MAC_RETURN_KEY, down: false, flags: 0 });
        if down.is_err() || up.is_err() {
            self.pipe_broke_mid_unlock = true;
        }
    }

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
