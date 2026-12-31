//! fb-ports (东家 12-31 问题 2「抢端口」): the program in front when a terminal is stopped. It goes with the hangup as
//! well, but a server may take a few seconds to (it closes its connections first). Until it has, its port is taken: a
//! kept terminal opened again at once runs its command again and finds 「端口已被占用」. So run waits for it before it
//! ends, a few seconds at most, and kills nothing: one that takes no notice of the hangup (`nohup`, a daemon that reads
//! it as "reload") is meant to stay, and the end record says only that it did ([`super::saved::End::front_left`]).

use std::time::Duration;

/// How long the program in front gets to go after the hangup before run ends anyway. It is not killed then.
pub(super) const FRONT_WAIT: Duration = Duration::from_secs(8);

/// The process group in front of the pty now, when it is not the program run itself (a shell at its prompt): what the
/// hangup about to come stops besides that program.
#[cfg(unix)]
pub(super) fn front(shared: &super::Shared) -> Option<i32> {
    use std::os::fd::AsRawFd;
    let (fd, child) = shared.pty.get()?;
    let g = unsafe { libc::tcgetpgrp(fd.as_raw_fd()) };
    other(g, *child)
}

/// The program in front of `child` now (the newest one it started, [`super::fg::foreground`]), when it is not `child`.
#[cfg(windows)]
pub(super) fn front(child: u32) -> Option<i32> {
    other(super::fg::foreground(child)?, child)
}

/// `g` unless it is no group or process at all, init's or `child`'s own.
fn other(g: i32, child: u32) -> Option<i32> {
    (g > 1 && g as u32 != child).then_some(g)
}

/// Waits up to `wait` for the process group `g` to be gone. Whether it is.
#[cfg(unix)]
pub(super) async fn gone(g: i32, wait: Duration) -> bool {
    let until = tokio::time::Instant::now() + wait;
    loop {
        if !alive(g) {
            return true;
        }
        if tokio::time::Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Whether some process is in the group `g`: one that may not be signalled from here (another user's) is.
#[cfg(unix)]
fn alive(g: i32) -> bool {
    let r = unsafe { libc::kill(-g, 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

/// Waits up to `wait` for the process `pid` to be gone (Windows ends it when the pseudo console closes, at the latest
/// a few seconds after its close event). Whether it is; one that cannot be opened is.
#[cfg(windows)]
pub(super) async fn gone(pid: i32, wait: Duration) -> bool {
    tokio::task::spawn_blocking(move || {
        use windows_sys::Win32::Foundation::{CloseHandle, FALSE, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, FALSE, pid as u32) };
        if h.is_null() {
            return true;
        }
        let w = unsafe { WaitForSingleObject(h, u32::try_from(wait.as_millis()).unwrap_or(u32::MAX)) };
        unsafe { CloseHandle(h) };
        w != WAIT_TIMEOUT
    })
    .await
    .unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_itself_init_and_none_are_not_one_in_front() {
        assert_eq!(other(42, 41), Some(42));
        assert_eq!(other(41, 41), None, "the shell at its prompt");
        assert_eq!(other(1, 41), None);
        assert_eq!(other(0, 41), None);
        assert_eq!(other(-1, 41), None, "tcgetpgrp failed");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_group_that_goes_is_waited_for_and_one_that_stays_is_left() {
        use std::os::unix::process::CommandExt;
        let mut quick = std::process::Command::new("sleep").arg("0.3").process_group(0).spawn().unwrap();
        let g = quick.id() as i32;
        let reaped = std::thread::spawn(move || quick.wait());
        let t = std::time::Instant::now();
        assert!(gone(g, Duration::from_secs(5)).await, "gone once it exited");
        assert!(t.elapsed() < Duration::from_secs(4));
        reaped.join().unwrap().unwrap();

        let mut stays = std::process::Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        let t = std::time::Instant::now();
        assert!(!gone(stays.id() as i32, Duration::from_millis(300)).await);
        assert!(t.elapsed() >= Duration::from_millis(300));
        assert!(alive(stays.id() as i32), "not killed");
        stays.kill().unwrap();
        stays.wait().unwrap();
    }
}
