//! When a file came into its directory, as the file systems of macOS and iOS keep it ("date added"). Unlike the inode change
//! time it stays when an attribute is written, which the system does whenever it opens a file; unlike the creation time it
//! stays when an older modification time is set. A rename inside the directory leaves it too.

use std::ffi::CString;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn added_time() -> libc::attrlist {
    libc::attrlist { bitmapcount: libc::ATTR_BIT_MAP_COUNT, reserved: 0, commonattr: libc::ATTR_CMN_ADDEDTIME, volattr: 0, dirattr: 0, fileattr: 0, forkattr: 0 }
}

/// In ms since the Unix epoch, links followed; None where the volume does not keep it.
pub fn ms(path: &Path) -> Option<u64> {
    /// As the call writes it: the fields are not aligned to 8.
    #[repr(C, packed(4))]
    #[derive(Default)]
    struct Reply {
        len: u32,
        sec: i64,
        nsec: i64,
    }
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let (mut want, mut r, size) = (added_time(), Reply::default(), size_of::<Reply>());
    // SAFETY: the path ends in a NUL, and no more than `size` bytes are written to `r`, for which any bytes are valid.
    let failed = unsafe { libc::getattrlist(path.as_ptr(), (&raw mut want).cast(), (&raw mut r).cast(), size, 0) } != 0;
    let (len, sec, nsec) = (r.len, r.sec, r.nsec);
    (!failed && len as usize == size && sec > 0).then(|| sec as u64 * 1000 + nsec as u64 / 1_000_000)
}

/// Makes it now. A volume that does not keep it has nothing to set.
pub fn set_now(f: &File) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (mut want, mut at) = (added_time(), [now.as_secs() as i64, now.subsec_nanos() as i64]);
    // SAFETY: the descriptor is open, and `at` is a timespec of the size told.
    unsafe { libc::fsetattrlist(f.as_raw_fd(), (&raw mut want).cast(), (&raw mut at).cast(), size_of_val(&at), 0) };
}
