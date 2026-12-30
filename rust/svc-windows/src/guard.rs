//! Install-directory ACL check and repair (spec §5.1, §18.2 #6, Plan F Task 2).
//!
//! Ensures the system-mode install directory is owned by Administrators (or SYSTEM),
//! has a protected DACL with inheritance enabled for children, and grants write access
//! ONLY to SYSTEM, Administrators, and TrustedInstaller.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{
    ERROR_SUCCESS, GENERIC_ALL, GENERIC_WRITE, HLOCAL, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, SetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    GetAce, GetSecurityDescriptorControl, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_APPEND_DATA, FILE_DELETE_CHILD, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, FILE_WRITE_EA,
};

const SYSTEM_SID: &str = "S-1-5-18";
const ADMINS_SID: &str = "S-1-5-32-544";
const TRUSTED_INSTALLER_SID: &str =
    "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const DELETE: u32 = 0x0001_0000;
const WRITE_DAC: u32 = 0x0004_0000;
const WRITE_OWNER: u32 = 0x0008_0000;

const WRITE_MASK: u32 = FILE_WRITE_DATA
    | FILE_APPEND_DATA
    | FILE_WRITE_EA
    | FILE_WRITE_ATTRIBUTES
    | FILE_DELETE_CHILD
    | DELETE
    | WRITE_DAC
    | WRITE_OWNER
    | GENERIC_WRITE
    | GENERIC_ALL;

fn wide_null(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<u16> = s.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"));
    }
    w.push(0);
    Ok(w)
}

unsafe fn sid_to_string(sid: PSID) -> Option<String> {
    if sid.is_null() {
        return None;
    }
    let mut ptr: *mut u16 = std::ptr::null_mut();
    if ConvertSidToStringSidW(sid, &mut ptr) == 0 || ptr.is_null() {
        return None;
    }
    let mut n = 0usize;
    while *ptr.add(n) != 0 {
        n += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n));
    LocalFree(ptr as HLOCAL);
    Some(s)
}

fn is_privileged_writer(sid: &str) -> bool {
    sid.eq_ignore_ascii_case(SYSTEM_SID)
        || sid.eq_ignore_ascii_case(ADMINS_SID)
        || sid.eq_ignore_ascii_case(TRUSTED_INSTALLER_SID)
}

/// Checks whether `dir` currently meets spec §5.1 install-directory permissions.
pub fn is_aligned(dir: &Path) -> io::Result<bool> {
    let w = wide_null(dir.as_os_str())?;
    let mut owner: PSID = std::ptr::null_mut();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();

    // SAFETY: queries owner + DACL on `dir`; `sd` is freed with `LocalFree`.
    let rc = unsafe {
        GetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }

    let aligned = unsafe {
        let mut ok = true;
        // 1. Owner must be Administrators or SYSTEM.
        match sid_to_string(owner) {
            Some(ref s) if s.eq_ignore_ascii_case(ADMINS_SID) || s.eq_ignore_ascii_case(SYSTEM_SID) => {}
            _ => ok = false,
        }

        // 2. DACL must be protected against parent inheritance.
        let mut control = 0u16;
        let mut rev = 0u32;
        if GetSecurityDescriptorControl(sd, &mut control, &mut rev) == 0
            || (control & SE_DACL_PROTECTED) == 0
        {
            ok = false;
        }

        // 3. Every allow ACE with write bits must belong only to SYSTEM / Admins / TrustedInstaller.
        if dacl.is_null() {
            ok = false;
        } else if ok {
            let count = (*dacl).AceCount;
            for i in 0..count {
                let mut ace_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
                if GetAce(dacl, u32::from(i), &mut ace_ptr) != 0 && !ace_ptr.is_null() {
                    let hdr = &*(ace_ptr as *const ACE_HEADER);
                    if hdr.AceType == ACCESS_ALLOWED_ACE_TYPE {
                        let allowed = &*(ace_ptr as *const ACCESS_ALLOWED_ACE);
                        if (allowed.Mask & WRITE_MASK) != 0 {
                            let sid_ptr = (&allowed.SidStart as *const u32) as PSID;
                            match sid_to_string(sid_ptr) {
                                Some(ref s) if is_privileged_writer(s) => {}
                                _ => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if !sd.is_null() {
            LocalFree(sd as HLOCAL);
        }
        ok
    };

    Ok(aligned)
}

/// Checks `dir` and repairs its owner + DACL if loosened.
/// Returns `Ok(true)` if permissions were changed, `Ok(false)` if already aligned.
pub fn align(dir: &Path) -> io::Result<bool> {
    if is_aligned(dir)? {
        return Ok(false);
    }

    // Owner: Administrators; Protected DACL with child inheritance (OICI):
    // SYSTEM: Full, Administrators: Full, Users: Read & Execute (0x1200a9).
    let sddl = wide_null(OsStr::new(
        "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)",
    ))?;
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: parses static SDDL into an OS-allocated security descriptor.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            std::ptr::null_mut(),
        )
    } == 0
        || sd.is_null()
    {
        return Err(io::Error::last_os_error());
    }

    let mut owner: PSID = std::ptr::null_mut();
    let mut owner_defaulted = 0i32;
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut dacl_present = 0i32;
    let mut dacl_defaulted = 0i32;
    let res = unsafe {
        let got_owner = GetSecurityDescriptorOwner(sd, &mut owner, &mut owner_defaulted) != 0;
        let got_dacl =
            GetSecurityDescriptorDacl(sd, &mut dacl_present, &mut dacl, &mut dacl_defaulted) != 0
                && dacl_present != 0;
        let out = if got_owner && got_dacl {
            let mut path_w = wide_null(dir.as_os_str())?;
            let rc = SetNamedSecurityInfoW(
                path_w.as_mut_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION
                    | DACL_SECURITY_INFORMATION
                    | PROTECTED_DACL_SECURITY_INFORMATION,
                owner,
                std::ptr::null_mut(),
                dacl,
                std::ptr::null_mut(),
            );
            if rc == ERROR_SUCCESS {
                Ok(true)
            } else {
                Err(io::Error::from_raw_os_error(rc as i32))
            }
        } else {
            Err(io::Error::last_os_error())
        };
        LocalFree(sd as HLOCAL);
        out
    };
    res
}

/// Replaces the DACL of `dir` by the protected one in `sddl` (a `D:P…` string; the owner is left as it is).
fn set_dacl(dir: &Path, sddl: &str) -> io::Result<()> {
    let sddl_w = wide_null(OsStr::new(sddl))?;
    let mut path_w = wide_null(dir.as_os_str())?;
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: parses the SDDL into an OS-allocated security descriptor, freed below on every path.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_w.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            std::ptr::null_mut(),
        )
    } == 0
        || sd.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `dacl` points into `sd`, which outlives its use; `path_w` is NUL-terminated.
    unsafe {
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let (mut present, mut defaulted) = (0i32, 0i32);
        let out = if GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) != 0 && present != 0 {
            let rc = SetNamedSecurityInfoW(
                path_w.as_mut_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                dacl,
                std::ptr::null_mut(),
            );
            if rc == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(io::Error::from_raw_os_error(rc as i32))
            }
        } else {
            Err(io::Error::last_os_error())
        };
        LocalFree(sd as HLOCAL);
        out
    }
}

/// Makes the prelogin security event ledger directory (security patrol spec §7.2.7) and gives it
/// `layout::sec_dir_sddl`: SYSTEM and Administrators full control, `owner` read only. Its files
/// inherit the same. Without a valid owner only SYSTEM and Administrators keep access.
pub fn prepare_sec_dir(dir: &Path, owner: Option<&str>) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    set_dacl(dir, &crate::layout::sec_dir_sddl(owner))
}
