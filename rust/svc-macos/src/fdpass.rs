//! Pass file descriptors over a Unix socket (SCM_RIGHTS).

use std::io;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};

const FD_SIZE: usize = std::mem::size_of::<RawFd>();

fn cmsg_buf(n_fds: usize) -> Vec<u64> {
    // SAFETY: CMSG_SPACE is a pure size computation.
    let bytes = unsafe { libc::CMSG_SPACE((n_fds * FD_SIZE) as u32) } as usize;
    vec![0u64; bytes.div_ceil(8)]
}

/// The fds travel with the first byte of `msg`, even if the send turns out short.
pub fn send_fds(sock: RawFd, msg: &[u8], fds: &[RawFd]) -> io::Result<()> {
    if msg.is_empty() && !fds.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "fds need at least one data byte",
        ));
    }
    let mut iov = libc::iovec {
        iov_base: msg.as_ptr() as *mut libc::c_void,
        iov_len: msg.len(),
    };
    // SAFETY: msghdr is plain data; all-zero is a valid initial value.
    let mut hdr: libc::msghdr = unsafe { std::mem::zeroed() };
    hdr.msg_iov = &mut iov;
    hdr.msg_iovlen = 1;
    let mut cbuf = cmsg_buf(fds.len());
    if !fds.is_empty() {
        hdr.msg_control = cbuf.as_mut_ptr().cast();
        // SAFETY: pure size computation.
        hdr.msg_controllen = unsafe { libc::CMSG_SPACE((fds.len() * FD_SIZE) as u32) } as _;
        // SAFETY: msg_control points at a zeroed, 8-aligned buffer of CMSG_SPACE bytes,
        // so the first cmsghdr is valid and CMSG_DATA has room for fds.len() fds.
        unsafe {
            let c = libc::CMSG_FIRSTHDR(&hdr);
            (*c).cmsg_level = libc::SOL_SOCKET;
            (*c).cmsg_type = libc::SCM_RIGHTS;
            (*c).cmsg_len = libc::CMSG_LEN((fds.len() * FD_SIZE) as u32) as _;
            std::ptr::copy_nonoverlapping(
                fds.as_ptr().cast::<u8>(),
                libc::CMSG_DATA(c),
                fds.len() * FD_SIZE,
            );
        }
    }
    loop {
        // SAFETY: hdr, iov and cbuf all outlive the call and are consistent.
        let n = unsafe { libc::sendmsg(sock, &hdr, 0) };
        if n >= 0 {
            return if n as usize == msg.len() {
                Ok(())
            } else {
                Err(io::Error::new(io::ErrorKind::WriteZero, "short sendmsg"))
            };
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// Receive data and up to `max_fds` fds. On macOS, fds beyond the buffer are installed by the
/// kernel but invisible to us, so only call this on authenticated peers.
pub fn recv_fds(sock: RawFd, buf: &mut [u8], max_fds: usize) -> io::Result<(usize, Vec<OwnedFd>)> {
    let mut iov = libc::iovec {
        iov_base: buf.as_mut_ptr().cast(),
        iov_len: buf.len(),
    };
    // SAFETY: msghdr is plain data; all-zero is a valid initial value.
    let mut hdr: libc::msghdr = unsafe { std::mem::zeroed() };
    hdr.msg_iov = &mut iov;
    hdr.msg_iovlen = 1;
    let mut cbuf = cmsg_buf(max_fds);
    hdr.msg_control = cbuf.as_mut_ptr().cast();
    // SAFETY: pure size computation.
    hdr.msg_controllen = unsafe { libc::CMSG_SPACE((max_fds * FD_SIZE) as u32) } as _;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let flags = libc::MSG_CMSG_CLOEXEC;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let flags = 0;
    let n = loop {
        // SAFETY: hdr, iov and cbuf all outlive the call and are consistent.
        let n = unsafe { libc::recvmsg(sock, &mut hdr, flags) };
        if n >= 0 {
            break n as usize;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    };
    let mut fds = Vec::new();
    let mut failed: Option<io::Error> = None;
    // SAFETY: the kernel filled hdr/cbuf; CMSG_* walk only within msg_controllen, and each
    // SCM_RIGHTS fd is a fresh descriptor now owned by this process.
    unsafe {
        let mut c = libc::CMSG_FIRSTHDR(&hdr);
        while !c.is_null() {
            if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                let data = libc::CMSG_DATA(c);
                // A truncated message may claim more than was delivered: clamp to the buffer.
                let end = (hdr.msg_control as *const u8).add(hdr.msg_controllen as usize);
                let avail = (end as usize).saturating_sub(data as usize);
                let data_len = ((*c).cmsg_len as usize)
                    .saturating_sub(libc::CMSG_LEN(0) as usize)
                    .min(avail);
                for i in 0..data_len / FD_SIZE {
                    let mut raw: RawFd = -1;
                    std::ptr::copy_nonoverlapping(
                        data.add(i * FD_SIZE),
                        (&mut raw as *mut RawFd).cast::<u8>(),
                        FD_SIZE,
                    );
                    let owned = OwnedFd::from_raw_fd(raw);
                    if libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) != 0 {
                        failed = Some(io::Error::last_os_error());
                    }
                    fds.push(owned);
                }
            }
            c = libc::CMSG_NXTHDR(&hdr, c);
        }
    }
    if let Some(e) = failed {
        return Err(e); // fds drop and close
    }
    if fds.len() > max_fds {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "too many fds"));
    }
    if hdr.msg_flags & libc::MSG_CTRUNC != 0 {
        drop(fds); // closes whatever did arrive
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "control message truncated",
        ));
    }
    Ok((n, fds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;

    fn pipe() -> (std::fs::File, std::fs::File) {
        let mut fds = [0; 2];
        // SAFETY: fds has room for two ints.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        // SAFETY: pipe just returned these two fresh fds, owned by us.
        unsafe {
            (
                std::fs::File::from_raw_fd(fds[0]),
                std::fs::File::from_raw_fd(fds[1]),
            )
        }
    }

    #[test]
    fn fds_cross_socketpair() {
        let (a, b) = UnixStream::pair().unwrap();
        let (mut r, w) = pipe();
        send_fds(a.as_raw_fd(), b"x", &[w.as_raw_fd()]).unwrap();
        drop(w);
        let mut buf = [0u8; 8];
        let (n, fds) = recv_fds(b.as_raw_fd(), &mut buf, 4).unwrap();
        assert_eq!((n, &buf[..n]), (1, &b"x"[..]));
        assert_eq!(fds.len(), 1);
        let fd = fds.into_iter().next().unwrap();
        let mut w2 = std::fs::File::from(fd);
        w2.write_all(b"hi").unwrap();
        drop(w2);
        let mut s = String::new();
        r.read_to_string(&mut s).unwrap();
        assert_eq!(s, "hi");
    }

    #[test]
    fn received_fds_are_cloexec() {
        let (a, b) = UnixStream::pair().unwrap();
        let (_r, w) = pipe();
        send_fds(a.as_raw_fd(), b"x", &[w.as_raw_fd()]).unwrap();
        let mut buf = [0u8; 1];
        let (_, fds) = recv_fds(b.as_raw_fd(), &mut buf, 1).unwrap();
        // SAFETY: fcntl on a valid fd.
        let fl = unsafe { libc::fcntl(fds[0].as_raw_fd(), libc::F_GETFD) };
        assert!(fl & libc::FD_CLOEXEC != 0);
    }

    #[test]
    fn never_more_than_max_fds() {
        let (a, b) = UnixStream::pair().unwrap();
        let (_r1, w1) = pipe();
        let (_r2, w2) = pipe();
        send_fds(a.as_raw_fd(), b"x", &[w1.as_raw_fd(), w2.as_raw_fd()]).unwrap();
        let mut buf = [0u8; 1];
        if let Ok((_, fds)) = recv_fds(b.as_raw_fd(), &mut buf, 1) {
            assert!(fds.len() <= 1);
        }
    }

    #[test]
    fn empty_msg_with_fds_rejected() {
        let (a, _b) = UnixStream::pair().unwrap();
        let (_r, w) = pipe();
        assert!(send_fds(a.as_raw_fd(), b"", &[w.as_raw_fd()]).is_err());
    }

    #[test]
    fn no_fds_and_truncation() {
        let (a, b) = UnixStream::pair().unwrap();
        send_fds(a.as_raw_fd(), b"plain", &[]).unwrap();
        let mut buf = [0u8; 8];
        let (n, fds) = recv_fds(b.as_raw_fd(), &mut buf, 2).unwrap();
        assert_eq!(n, 5);
        assert!(fds.is_empty());

        // Two fds sent, room for one: control message truncated -> error.
        let (_r1, w1) = pipe();
        let (_r2, w2) = pipe();
        send_fds(a.as_raw_fd(), b"x", &[w1.as_raw_fd(), w2.as_raw_fd()]).unwrap();
        assert!(recv_fds(b.as_raw_fd(), &mut buf, 1).is_err());
    }
}
