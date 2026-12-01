//! What the daemon asks the system: who holds the console, whether the owner has a session,
//! whether the owner's data root can be read, and where a user's home is.

use crate::policy::Console;
use std::path::{Path, PathBuf};

pub trait System: Send + Sync {
    fn console(&self, owner_uid: u32) -> Console;
    fn owner_session(&self, owner_uid: u32) -> bool;
    fn readable(&self, root: &Path) -> bool;
    fn home(&self, uid: u32) -> Option<PathBuf>;
    /// The uid and canonical login name for a login name (`set-owner`).
    fn user(&self, name: &str) -> Option<(u32, String)>;
}

/// Who holds the console, from the owner of `/dev/console` (`None` when it can't be read).
/// Root or the `loginwindow` user means the login window is up.
pub fn classify(console_uid: Option<u32>, console_name: Option<&str>, owner_uid: u32) -> Console {
    match console_uid {
        None | Some(0) => Console::LoginWindow,
        Some(_) if console_name == Some("loginwindow") => Console::LoginWindow,
        Some(u) if u == owner_uid => Console::Owner,
        Some(_) => Console::Other,
    }
}

/// The production system: `/dev/console`, `launchctl print gui/<uid>`, `getpwuid_r`.
pub struct MacSystem;

impl System for MacSystem {
    fn console(&self, owner_uid: u32) -> Console {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata("/dev/console").ok().map(|m| m.uid());
        let name = uid
            .filter(|u| *u != 0 && *u != owner_uid)
            .and_then(user_name);
        classify(uid, name.as_deref(), owner_uid)
    }

    fn owner_session(&self, owner_uid: u32) -> bool {
        std::process::Command::new("/bin/launchctl")
            .args(["print", &format!("gui/{owner_uid}")])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn readable(&self, root: &Path) -> bool {
        std::fs::read_dir(root).is_ok()
    }

    fn home(&self, uid: u32) -> Option<PathBuf> {
        crate::owner::home_of(uid)
    }

    fn user(&self, name: &str) -> Option<(u32, String)> {
        crate::owner::user_by_name(name)
    }
}

/// The login name of `uid` (`getpwuid_r`).
fn user_name(uid: u32) -> Option<String> {
    use std::ffi::CStr;
    // SAFETY: passwd is plain data; all-zero is a valid initial value.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0u8; 16 * 1024];
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: pw, buf and out are valid for the call; buf.len() is its real size.
    let rc = unsafe {
        libc::getpwuid_r(
            uid as libc::uid_t,
            &mut pw,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut out,
        )
    };
    if rc != 0 || out.is_null() || pw.pw_name.is_null() {
        return None;
    }
    // SAFETY: on success pw_name points at a NUL-terminated string inside buf, still alive.
    let name = unsafe { CStr::from_ptr(pw.pw_name) };
    Some(name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_table() {
        assert_eq!(classify(None, None, 501), Console::LoginWindow);
        assert_eq!(classify(Some(0), None, 501), Console::LoginWindow);
        assert_eq!(
            classify(Some(88), Some("loginwindow"), 501),
            Console::LoginWindow
        );
        assert_eq!(classify(Some(501), None, 501), Console::Owner);
        assert_eq!(classify(Some(502), Some("guest"), 501), Console::Other);
    }

    #[test]
    fn user_name_of_root() {
        assert_eq!(user_name(0).as_deref(), Some("root"));
    }
}
