//! The owner file: who the machine belongs to (`uid=501` / `name=bruce`).

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub uid: u32,
    pub name: String,
}

pub fn parse_owner(text: &str) -> Option<Owner> {
    let (mut uid, mut name) = (None, None);
    for line in text.lines() {
        match line.split_once('=') {
            Some(("uid", v)) => uid = v.trim().parse().ok(),
            Some(("name", v)) => name = Some(v.trim().to_string()).filter(|n| !n.is_empty()),
            _ => {}
        }
    }
    Some(Owner {
        uid: uid?,
        name: name?,
    })
}

pub fn format_owner(o: &Owner) -> String {
    format!("uid={}\nname={}\n", o.uid, o.name)
}

pub fn read_owner(path: &Path) -> Option<Owner> {
    parse_owner(&std::fs::read_to_string(path).ok()?)
}

/// The home directory of `uid` (`getpwuid_r`).
#[cfg(unix)]
pub fn home_of(uid: u32) -> Option<std::path::PathBuf> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt;
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0u8; 16 * 1024];
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe {
        libc::getpwuid_r(
            uid as libc::uid_t,
            &mut pw,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut out,
        )
    };
    if rc != 0 || out.is_null() || pw.pw_dir.is_null() {
        return None;
    }
    let dir = unsafe { CStr::from_ptr(pw.pw_dir) };
    Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(
        dir.to_bytes(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_and_roundtrip() {
        let o = parse_owner("uid=501\nname=bruce\nextra=1\n").unwrap();
        assert_eq!(
            o,
            Owner {
                uid: 501,
                name: "bruce".into()
            }
        );
        assert_eq!(parse_owner(&format_owner(&o)), Some(o));
        assert_eq!(parse_owner("uid=x\nname=a"), None);
        assert_eq!(parse_owner(""), None);
        assert_eq!(parse_owner("name=a"), None);
    }
    #[test]
    fn read_owner_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("owner");
        assert_eq!(read_owner(&p), None);
        std::fs::write(&p, "uid=7\nname=x\n").unwrap();
        assert_eq!(read_owner(&p).unwrap().uid, 7);
    }
}
