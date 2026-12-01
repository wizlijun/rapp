//! Talking to `rapp-daemon` from the outside: one request, one reply line (the owner's service
//! for updates and status, `rapp owner`).

use crate::proto::{decode_line, encode_line, Request, Response};
use std::path::Path;
use std::time::Duration;

/// A reply to [`request`] longer than this is not the daemon's (a status reply is well under it).
const MAX_REPLY: u64 = 64 * 1024;

/// One blocking request/reply on a fresh connection. Each read and write gives up after
/// `timeout`. Errors are short Chinese phrases fit for a screen or a terminal.
pub fn request(sock: &Path, req: &Request, timeout: Duration) -> Result<Response, String> {
    use std::io::{BufRead, Read, Write};
    let mut s = std::os::unix::net::UnixStream::connect(sock)
        .map_err(|_| "连不上 rapp-daemon".to_string())?;
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    s.write_all(encode_line(req).as_bytes())
        .map_err(|_| "发不出请求给 rapp-daemon".to_string())?;
    let mut line = Vec::new();
    std::io::BufReader::new(s.take(MAX_REPLY + 1))
        .read_until(b'\n', &mut line)
        .map_err(|_| "rapp-daemon 没有回应".to_string())?;
    if line.last() != Some(&b'\n') {
        return Err("rapp-daemon 的回应不完整".into());
    }
    decode_line::<Response>(&String::from_utf8_lossy(&line))
        .map_err(|_| "rapp-daemon 的回应看不懂".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};

    #[test]
    fn request_roundtrip_and_absent() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.sock");
        assert_eq!(
            request(&p, &Request::Status, Duration::from_secs(1)).unwrap_err(),
            "连不上 rapp-daemon"
        );
        let l = std::os::unix::net::UnixListener::bind(&p).unwrap();
        let t = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = std::io::BufReader::new(s);
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            assert_eq!(line, "{\"cmd\":\"set-owner\",\"name\":\"bob\"}\n");
            r.get_mut()
                .write_all(b"{\"ok\":false,\"error\":\"no such user\"}\n")
                .unwrap();
        });
        let r = request(
            &p,
            &Request::SetOwner { name: "bob".into() },
            Duration::from_secs(2),
        )
        .unwrap();
        assert!(!r.ok);
        assert_eq!(r.error.as_deref(), Some("no such user"));
        t.join().unwrap();
    }
}
