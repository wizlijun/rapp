//! System service settings (`HKLM\Software\rapp`), SID validation, and owner-claim window logic.

use std::io;
use std::sync::Mutex;

use crate::proto::Mode;

/// Persisted settings for the Windows system service (`HKLM\Software\rapp`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Owner account SID (`S-1-5-21-…`), never a username.
    pub owner: Option<String>,
    /// Installed mode (`Mode::System` or `Mode::User`).
    pub mode: Option<Mode>,
    /// Unix timestamp (seconds) until which `claim-owner` is accepted.
    pub claim_until: Option<u64>,
    /// Saved `SoftwareSASGeneration` value prior to installation:
    /// - `None`: not recorded
    /// - `Some(None)`: value did not exist before installation
    /// - `Some(Some(v))`: previous DWORD value
    pub sas_policy_before: Option<Option<u32>>,
    /// Override update manifest URL (SYSTEM/Admins writable only).
    pub update_url: Option<String>,
}

/// Abstract backing store for `Settings` (Windows registry in production, `MemoryStore` in tests).
pub trait Store: Send + Sync {
    fn load(&self) -> Settings;
    fn save(&self, s: &Settings) -> io::Result<()>;
}

/// In-memory `Store` for unit and integration tests.
pub struct MemoryStore {
    inner: Mutex<Settings>,
}

impl MemoryStore {
    pub fn new(initial: Settings) -> Self {
        Self { inner: Mutex::new(initial) }
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new(Settings::default())
    }
}

impl Store for MemoryStore {
    fn load(&self) -> Settings {
        self.inner.lock().unwrap().clone()
    }

    fn save(&self, s: &Settings) -> io::Result<()> {
        *self.inner.lock().unwrap() = s.clone();
        Ok(())
    }
}

/// Validates a canonical Windows SID string: starts with `S-1-`, digits and dashes only,
/// at least an authority and one sub-authority, and at most 184 characters.
pub fn valid_sid(s: &str) -> bool {
    if s.len() > 184 {
        return false;
    }
    let Some(rest) = s.strip_prefix("S-1-") else {
        return false;
    };
    let mut parts = 0usize;
    for seg in rest.split('-') {
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        parts += 1;
    }
    parts >= 2
}

/// Checks whether a `claim-owner` request may be accepted right now (plan F Decision 1).
pub fn may_claim(s: &Settings, now: u64, peer_interactive: bool) -> Result<(), &'static str> {
    if s.owner.is_some() {
        return Err("owner already set");
    }
    match s.claim_until {
        Some(until) if until > 0 && now <= until => {}
        _ => return Err("no claim window"),
    }
    if !peer_interactive {
        return Err("not interactive");
    }
    Ok(())
}

#[cfg(windows)]
pub struct Registry;

#[cfg(windows)]
mod win_reg {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HLOCAL, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        LookupAccountNameW, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SID_NAME_USE,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE,
        KEY_WOW64_64KEY, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_QWORD, REG_SZ,
    };

    const SUBKEY: &str = r"Software\rapp";
    const SAS_POLICY_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
    const SAS_POLICY_VAL: &str = "SoftwareSASGeneration";
    const PROFILE_LIST_KEY: &str =
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    struct OwnedKey(HKEY);
    impl Drop for OwnedKey {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is an open registry key handle owned by this guard.
                unsafe {
                    RegCloseKey(self.0);
                }
            }
        }
    }

    struct OwnedSd(PSECURITY_DESCRIPTOR);
    impl Drop for OwnedSd {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
                unsafe {
                    LocalFree(self.0 as HLOCAL);
                }
            }
        }
    }

    fn read_sz(key: HKEY, name: &str) -> Option<String> {
        let wname = wide(name);
        let mut kind = 0u32;
        let mut bytes = 0u32;
        // SAFETY: queries value size and type from an open HKEY.
        let rc = unsafe {
            RegQueryValueExW(
                key,
                wname.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut bytes,
            )
        };
        if rc != ERROR_SUCCESS || kind != REG_SZ || bytes < 2 {
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        // SAFETY: `buf` has space for at least `bytes` bytes.
        let rc = unsafe {
            RegQueryValueExW(
                key,
                wname.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if rc != ERROR_SUCCESS || kind != REG_SZ {
            return None;
        }
        let len = (bytes as usize) / 2;
        let slice = &buf[..len.min(buf.len())];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        Some(String::from_utf16_lossy(&slice[..end]))
    }

    fn read_u64(key: HKEY, name: &str) -> Option<u64> {
        let wname = wide(name);
        let mut kind = 0u32;
        let mut bytes = 0u32;
        // SAFETY: queries value size and type from an open HKEY.
        let rc = unsafe {
            RegQueryValueExW(
                key,
                wname.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut bytes,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        match kind {
            REG_QWORD if bytes == 8 => {
                let mut v = 0u64;
                let mut sz = 8u32;
                let rc = unsafe {
                    RegQueryValueExW(
                        key,
                        wname.as_ptr(),
                        std::ptr::null_mut(),
                        &mut kind,
                        (&mut v as *mut u64).cast(),
                        &mut sz,
                    )
                };
                (rc == ERROR_SUCCESS).then_some(v)
            }
            REG_DWORD if bytes == 4 => {
                let mut v = 0u32;
                let mut sz = 4u32;
                let rc = unsafe {
                    RegQueryValueExW(
                        key,
                        wname.as_ptr(),
                        std::ptr::null_mut(),
                        &mut kind,
                        (&mut v as *mut u32).cast(),
                        &mut sz,
                    )
                };
                (rc == ERROR_SUCCESS).then_some(u64::from(v))
            }
            REG_SZ => read_sz(key, name).and_then(|s| s.parse::<u64>().ok()),
            _ => None,
        }
    }

    fn read_dword(key: HKEY, name: &str) -> Option<u32> {
        let wname = wide(name);
        let mut kind = 0u32;
        let mut val = 0u32;
        let mut sz = 4u32;
        // SAFETY: reads a 4-byte REG_DWORD into `val`.
        let rc = unsafe {
            RegQueryValueExW(
                key,
                wname.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                (&mut val as *mut u32).cast(),
                &mut sz,
            )
        };
        (rc == ERROR_SUCCESS && kind == REG_DWORD).then_some(val)
    }

    fn write_sz(key: HKEY, name: &str, value: &str) -> io::Result<()> {
        let wname = wide(name);
        let wval = wide(value);
        let rc = unsafe {
            RegSetValueExW(
                key,
                wname.as_ptr(),
                0,
                REG_SZ,
                wval.as_ptr().cast(),
                (wval.len() * 2) as u32,
            )
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(rc as i32))
        }
    }

    fn write_qword(key: HKEY, name: &str, value: u64) -> io::Result<()> {
        let wname = wide(name);
        let rc = unsafe {
            RegSetValueExW(
                key,
                wname.as_ptr(),
                0,
                REG_QWORD,
                (&value as *const u64).cast(),
                8,
            )
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(rc as i32))
        }
    }

    fn write_dword(key: HKEY, name: &str, value: u32) -> io::Result<()> {
        let wname = wide(name);
        let rc = unsafe {
            RegSetValueExW(
                key,
                wname.as_ptr(),
                0,
                REG_DWORD,
                (&value as *const u32).cast(),
                4,
            )
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(rc as i32))
        }
    }

    fn delete_val(key: HKEY, name: &str) -> io::Result<()> {
        let wname = wide(name);
        let rc = unsafe { RegDeleteValueW(key, wname.as_ptr()) };
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(rc as i32))
        }
    }

    fn read_sas_before(key: HKEY) -> Option<Option<u32>> {
        if let Some(v) = read_dword(key, "SasPolicyBefore") {
            return Some(Some(v));
        }
        if read_sz(key, "SasPolicyBefore").as_deref() == Some("none") {
            return Some(None);
        }
        None
    }

    /// Reads the current `SoftwareSASGeneration` policy DWORD from HKLM (64-bit view).
    pub fn read_sas_policy() -> Option<u32> {
        let sub = wide(SAS_POLICY_KEY);
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                sub.as_ptr(),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut hkey,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let _guard = OwnedKey(hkey);
        read_dword(hkey, SAS_POLICY_VAL)
    }

    /// Reads `ProfileImagePath` for `sid` from `HKLM\...\ProfileList\<sid>` (64-bit view).
    pub fn profile_image_path(sid: &str) -> Option<std::path::PathBuf> {
        if !valid_sid(sid) {
            return None;
        }
        let path = format!(r"{PROFILE_LIST_KEY}\{sid}");
        let sub = wide(&path);
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                sub.as_ptr(),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut hkey,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let _guard = OwnedKey(hkey);
        // ProfileImagePath is usually REG_EXPAND_SZ or REG_SZ; read both.
        let wname = wide("ProfileImagePath");
        let mut kind = 0u32;
        let mut bytes = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                wname.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut bytes,
            )
        };
        if rc != ERROR_SUCCESS || bytes < 2 {
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                wname.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let len = (bytes as usize) / 2;
        let slice = &buf[..len.min(buf.len())];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let raw = String::from_utf16_lossy(&slice[..end]);
        if raw.is_empty() {
            return None;
        }
        Some(std::path::PathBuf::from(raw))
    }

    /// Reads `UpdateUrl` override from `HKCU\Software\rapp` (user mode, Plan G Decision 4).
    pub fn read_user_update_url() -> Option<String> {
        let sub = wide(SUBKEY);
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut hkey,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let _guard = OwnedKey(hkey);
        read_sz(hkey, "UpdateUrl").filter(|s| !s.is_empty())
    }

    /// Resolves a Windows account name (`DOMAIN\user`, `.\user`, `user`, or an already-valid SID)
    /// into its canonical SID string via `LookupAccountNameW`.
    pub fn lookup_account_sid(account: &str) -> io::Result<String> {
        let trimmed = account.trim();
        if trimmed.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty account"));
        }
        if valid_sid(trimmed) {
            return Ok(trimmed.to_string());
        }
        let w = wide(trimmed);
        let mut sid_len = 0u32;
        let mut dom_len = 0u32;
        let mut use_kind: SID_NAME_USE = 0;
        // SAFETY: first call queries required buffer lengths.
        unsafe {
            LookupAccountNameW(
                std::ptr::null(),
                w.as_ptr(),
                std::ptr::null_mut(),
                &mut sid_len,
                std::ptr::null_mut(),
                &mut dom_len,
                &mut use_kind,
            );
        }
        if sid_len == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut sid_buf = vec![0u8; sid_len as usize];
        let mut dom_buf = vec![0u16; dom_len.max(1) as usize];
        // SAFETY: buffers match the sizes returned by the probe call.
        let ok = unsafe {
            LookupAccountNameW(
                std::ptr::null(),
                w.as_ptr(),
                sid_buf.as_mut_ptr().cast(),
                &mut sid_len,
                dom_buf.as_mut_ptr(),
                &mut dom_len,
                &mut use_kind,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut ptr: *mut u16 = std::ptr::null_mut();
        // SAFETY: `sid_buf` holds a valid SID populated by `LookupAccountNameW`.
        if unsafe { ConvertSidToStringSidW(sid_buf.as_mut_ptr() as PSID, &mut ptr) } == 0
            || ptr.is_null()
        {
            return Err(io::Error::last_os_error());
        }
        let s = unsafe {
            let mut n = 0usize;
            while *ptr.add(n) != 0 {
                n += 1;
            }
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n));
            LocalFree(ptr as HLOCAL);
            out
        };
        if valid_sid(&s) {
            Ok(s)
        } else {
            Err(io::Error::new(io::ErrorKind::InvalidData, "resolved SID is invalid"))
        }
    }

    impl Store for Registry {
        fn load(&self) -> Settings {
            let sub = wide(SUBKEY);
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = unsafe {
                RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    sub.as_ptr(),
                    0,
                    KEY_READ | KEY_WOW64_64KEY,
                    &mut hkey,
                )
            };
            if rc != ERROR_SUCCESS {
                return Settings::default();
            }
            let _guard = OwnedKey(hkey);
            let owner = read_sz(hkey, "Owner").filter(|s| valid_sid(s));
            let mode = match read_sz(hkey, "Mode").as_deref() {
                Some("system") => Some(Mode::System),
                Some("user") => Some(Mode::User),
                _ => None,
            };
            let claim_until = read_u64(hkey, "ClaimUntil");
            let sas_policy_before = read_sas_before(hkey);
            let update_url = read_sz(hkey, "UpdateUrl").filter(|s| !s.is_empty());
            Settings { owner, mode, claim_until, sas_policy_before, update_url }
        }

        fn save(&self, s: &Settings) -> io::Result<()> {
            if let Some(ref owner) = s.owner {
                if !valid_sid(owner) {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid owner SID"));
                }
            }
            // Key writable only by SYSTEM and Administrators; readable by Authenticated Users.
            let sddl = wide("D:P(A;CI;GA;;;SY)(A;CI;GA;;;BA)(A;CI;GR;;;AU)");
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut sd,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || sd.is_null() {
                return Err(io::Error::last_os_error());
            }
            let _sd_guard = OwnedSd(sd);
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };

            let sub = wide(SUBKEY);
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_LOCAL_MACHINE,
                    sub.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE | KEY_SET_VALUE | KEY_WOW64_64KEY,
                    &sa,
                    &mut hkey,
                    std::ptr::null_mut(),
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(rc as i32));
            }
            let _guard = OwnedKey(hkey);

            match s.owner.as_deref() {
                Some(o) => write_sz(hkey, "Owner", o)?,
                None => delete_val(hkey, "Owner")?,
            }
            match s.mode {
                Some(Mode::System) => write_sz(hkey, "Mode", "system")?,
                Some(Mode::User) => write_sz(hkey, "Mode", "user")?,
                None => delete_val(hkey, "Mode")?,
            }
            match s.claim_until {
                Some(ts) => write_qword(hkey, "ClaimUntil", ts)?,
                None => delete_val(hkey, "ClaimUntil")?,
            }
            match s.sas_policy_before {
                Some(Some(v)) => write_dword(hkey, "SasPolicyBefore", v)?,
                Some(None) => write_sz(hkey, "SasPolicyBefore", "none")?,
                None => delete_val(hkey, "SasPolicyBefore")?,
            }
            match s.update_url.as_deref() {
                Some(u) if !u.is_empty() => write_sz(hkey, "UpdateUrl", u)?,
                _ => delete_val(hkey, "UpdateUrl")?,
            }
            Ok(())
        }
    }
}

#[cfg(windows)]
pub use win_reg::{lookup_account_sid, profile_image_path, read_sas_policy, read_user_update_url};
