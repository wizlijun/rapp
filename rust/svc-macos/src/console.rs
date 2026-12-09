//! What the daemon asks the system: who holds the console, who is on the screen, whether the
//! owner has a session, whether the owner's data root can be read, and where a user's home is.

use crate::policy::Console;
use std::path::{Path, PathBuf};

pub trait System: Send + Sync {
    fn console(&self, owner_uid: u32) -> Console;
    fn owner_session(&self, owner_uid: u32) -> bool;
    fn readable(&self, root: &Path) -> bool;
    fn home(&self, uid: u32) -> Option<PathBuf>;
    /// Whose session is on the screen by `IOConsoleUsers` (0 = the login window); `None` when unclear.
    fn screen_uid(&self) -> Option<u32>;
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

    fn screen_uid(&self) -> Option<u32> {
        screen_uid()
    }

    fn user(&self, name: &str) -> Option<(u32, String)> {
        crate::owner::user_by_name(name)
    }
}

/// One entry of the kernel's `IOConsoleUsers`, the fields that say who is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleEntry {
    /// `kCGSSessionUserIDKey`
    pub uid: Option<i64>,
    /// `kCGSSessionOnConsoleKey`
    pub on_console: Option<bool>,
    /// `kCGSessionLoginDoneKey`
    pub login_done: Option<bool>,
}

/// Exactly one session on the screen. Root (uid 0) with its login not done is the login window
/// (`Some(0)`); a user (uid >= 1) with login done is that user. Anything else is `None`.
/// The same rule as Swift's `screenOwner(consoleUsers:)` (Sources/RappCore/ScreenOwner.swift).
pub fn screen_uid_from(users: &[ConsoleEntry]) -> Option<u32> {
    let mut shown = users.iter().filter(|e| e.on_console == Some(true));
    let e = shown.next()?;
    if shown.next().is_some() {
        return None;
    }
    let uid = u32::try_from(e.uid?).ok()?;
    let done = e.login_done == Some(true);
    match (uid, done) {
        (0, false) => Some(0),
        (0, true) => None,
        (u, true) => Some(u),
        (_, false) => None,
    }
}

/// Whose session is on the screen right now, read from the kernel (spec §5.1).
pub fn screen_uid() -> Option<u32> {
    screen_uid_from(&console_users()?)
}

/// `IOConsoleUsers` from the IORegistry root; `None` when it cannot be read.
pub fn console_users() -> Option<Vec<ConsoleEntry>> {
    iokit::console_users()
}

/// The smallest IOKit / CoreFoundation surface `console_users` needs.
mod iokit {
    use super::ConsoleEntry;
    use std::ffi::{c_char, c_void, CStr};

    type CFTypeRef = *const c_void;
    type CFIndex = isize;
    type CFTypeID = usize;
    type IoObject = u32;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(
            alloc: CFTypeRef,
            s: *const c_char,
            encoding: u32,
        ) -> CFTypeRef;
        fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
        fn CFArrayGetTypeID() -> CFTypeID;
        fn CFArrayGetCount(a: CFTypeRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(a: CFTypeRef, i: CFIndex) -> CFTypeRef;
        fn CFDictionaryGetTypeID() -> CFTypeID;
        fn CFDictionaryGetValue(d: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFNumberGetTypeID() -> CFTypeID;
        fn CFNumberGetValue(n: CFTypeRef, ty: CFIndex, out: *mut c_void) -> u8;
        fn CFBooleanGetTypeID() -> CFTypeID;
        fn CFBooleanGetValue(b: CFTypeRef) -> u8;
    }

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IORegistryGetRootEntry(main_port: u32) -> IoObject;
        fn IORegistryEntryCreateCFProperty(
            entry: IoObject,
            key: CFTypeRef,
            alloc: CFTypeRef,
            options: u32,
        ) -> CFTypeRef;
        fn IOObjectRelease(o: IoObject) -> i32;
    }

    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
    const SINT64: CFIndex = 4; // kCFNumberSInt64Type
    const MAIN_PORT_DEFAULT: u32 = 0; // kIOMainPortDefault

    /// A CF object this code created (or copied); released on drop.
    struct Owned(CFTypeRef);

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: self.0 came from a Create/Copy call and is released exactly once.
                unsafe { CFRelease(self.0) }
            }
        }
    }

    fn cfstr(s: &CStr) -> Owned {
        // SAFETY: s is NUL-terminated; a null allocator means the default one.
        Owned(unsafe { CFStringCreateWithCString(std::ptr::null(), s.as_ptr(), UTF8) })
    }

    /// SAFETY (callers): `d` is a live CFDictionary and `key` a live CFString.
    unsafe fn number(d: CFTypeRef, key: &Owned) -> Option<i64> {
        let v = CFDictionaryGetValue(d, key.0);
        if v.is_null() || CFGetTypeID(v) != CFNumberGetTypeID() {
            return None;
        }
        let mut out: i64 = 0;
        (CFNumberGetValue(v, SINT64, (&mut out as *mut i64).cast()) != 0).then_some(out)
    }

    /// SAFETY (callers): `d` is a live CFDictionary and `key` a live CFString.
    unsafe fn boolean(d: CFTypeRef, key: &Owned) -> Option<bool> {
        let v = CFDictionaryGetValue(d, key.0);
        if v.is_null() || CFGetTypeID(v) != CFBooleanGetTypeID() {
            return None;
        }
        Some(CFBooleanGetValue(v) != 0)
    }

    pub(super) fn console_users() -> Option<Vec<ConsoleEntry>> {
        let key = cfstr(c"IOConsoleUsers");
        if key.0.is_null() {
            return None;
        }
        // SAFETY: no preconditions; the entry is released below.
        let root = unsafe { IORegistryGetRootEntry(MAIN_PORT_DEFAULT) };
        if root == 0 {
            return None;
        }
        // SAFETY: root is a live registry entry and key a live CFString; the result is ours.
        let users =
            Owned(unsafe { IORegistryEntryCreateCFProperty(root, key.0, std::ptr::null(), 0) });
        // SAFETY: root came from IORegistryGetRootEntry and is released once.
        unsafe { IOObjectRelease(root) };
        // SAFETY: users is null-checked before use; CFGetTypeID takes any live CF object.
        if users.0.is_null() || unsafe { CFGetTypeID(users.0) != CFArrayGetTypeID() } {
            return None;
        }
        let (uid, on, done) = (
            cfstr(c"kCGSSessionUserIDKey"),
            cfstr(c"kCGSSessionOnConsoleKey"),
            cfstr(c"kCGSessionLoginDoneKey"),
        );
        if uid.0.is_null() || on.0.is_null() || done.0.is_null() {
            return None;
        }
        // SAFETY: users is a live CFArray; each element is checked to be a CFDictionary before
        // it is read, and stays alive while `users` does.
        unsafe {
            let n = CFArrayGetCount(users.0);
            let mut out = Vec::with_capacity(n.max(0) as usize);
            for i in 0..n {
                let d = CFArrayGetValueAtIndex(users.0, i);
                if d.is_null() || CFGetTypeID(d) != CFDictionaryGetTypeID() {
                    continue;
                }
                out.push(ConsoleEntry {
                    uid: number(d, &uid),
                    on_console: boolean(d, &on),
                    login_done: boolean(d, &done),
                });
            }
            Some(out)
        }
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

    fn lw(on: bool, done: bool) -> ConsoleEntry {
        ConsoleEntry {
            uid: Some(0),
            on_console: Some(on),
            login_done: Some(done),
        }
    }
    fn user(uid: i64, on: bool) -> ConsoleEntry {
        ConsoleEntry {
            uid: Some(uid),
            on_console: Some(on),
            login_done: Some(true),
        }
    }

    /// The same cases as Swift's `ScreenOwnerTests` (Sources/RappCore/ScreenOwner.swift).
    #[test]
    fn screen_uid_from_table() {
        assert_eq!(
            screen_uid_from(&[lw(true, false), user(502, false)]),
            Some(0)
        );
        assert_eq!(
            screen_uid_from(&[lw(false, false), user(502, true)]),
            Some(502)
        );
        assert_eq!(screen_uid_from(&[user(501, true), user(502, true)]), None);
        assert_eq!(screen_uid_from(&[lw(true, true)]), None);
        assert_eq!(screen_uid_from(&[]), None);
        // A user whose login is not done yet, or entries missing a field: unclear.
        let mut half = user(502, true);
        half.login_done = Some(false);
        assert_eq!(screen_uid_from(&[lw(false, false), half]), None);
        let mut no_done = lw(true, false);
        no_done.login_done = None;
        assert_eq!(screen_uid_from(&[no_done]), Some(0));
        let mut no_uid = user(502, true);
        no_uid.uid = None;
        assert_eq!(screen_uid_from(&[no_uid]), None);
        assert_eq!(screen_uid_from(&[user(-1, true)]), None);
        let mut no_on = user(502, true);
        no_on.on_console = None;
        assert_eq!(screen_uid_from(&[lw(false, false), no_on]), None);
    }

    /// The real registry answers, with the fields read (who it names depends on the machine).
    #[test]
    fn screen_uid_reads_the_registry() {
        let users = console_users().expect("IOConsoleUsers");
        assert!(
            users
                .iter()
                .any(|e| e.uid.is_some() && e.on_console.is_some() && e.login_done.is_some()),
            "{users:?}"
        );
    }

    #[test]
    fn user_name_of_root() {
        assert_eq!(user_name(0).as_deref(), Some("root"));
    }
}
