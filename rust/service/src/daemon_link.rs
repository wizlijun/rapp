//! The owner's service reporting to `rapp-daemon` (macOS system mode, design §5.3).
//!
//! `rapp-service --resident system` (not `--prelogin`) says `hello` before it goes online. The
//! daemon stops the prelogin instance first and only then answers, so one device ID is never
//! online twice. The connection then stays open for the service's whole life: the daemon counts
//! the owner online while it is open, and closing it starts the daemon's 10 s grace.

use rapp_svc_macos::proto::{decode_line, encode_line, Request, Response};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

/// A reply line longer than this is not the daemon's.
const MAX_LINE: usize = 4096;

/// Holds the `hello` connection open; dropping it tells the daemon the owner went offline.
pub struct HelloLink {
    _stream: UnixStream,
}

pub enum HelloOutcome {
    /// Prelogin is stopped; keep the link for as long as the service runs.
    Ready(HelloLink),
    /// No daemon (user install, old install) or it did not answer in time: carry on as before.
    Absent,
    /// The daemon answered with an error (e.g. `owner only`).
    Refused(String),
}

/// How long to wait for the daemon's answer once connected: it answers only after prelogin has
/// stopped, which can take its 2 s SIGTERM grace plus up to 5 s after SIGKILL.
pub const HELLO_REPLY_WAIT: Duration = Duration::from_secs(10);

/// No socket, nobody listening, or the connection gone before any answer: `Absent` at once.
/// Not connected within `connect`, or connected but no answer within `reply`: `Absent`, with a
/// line on stderr.
pub async fn hello(sock: &Path, connect: Duration, reply: Duration) -> HelloOutcome {
    let s = match tokio::time::timeout(connect, UnixStream::connect(sock)).await {
        Ok(Ok(s)) => s,
        Ok(Err(_)) => return HelloOutcome::Absent,
        Err(_) => {
            eprintln!("rapp-service: could not connect to rapp-daemon within {connect:?}; going on without it");
            return HelloOutcome::Absent;
        }
    };
    match tokio::time::timeout(reply, exchange(s)).await {
        Ok(out) => out,
        Err(_) => {
            eprintln!("rapp-service: rapp-daemon did not answer hello within {reply:?}; going on without it");
            HelloOutcome::Absent
        }
    }
}

async fn exchange(mut s: UnixStream) -> HelloOutcome {
    // A send or read that fails, or EOF before any answer, is "nobody there" too: a connect can
    // race a listener that is just closing and then fail on the first write (EPIPE).
    if s.write_all(encode_line(&Request::Hello).as_bytes()).await.is_err() {
        return HelloOutcome::Absent;
    }
    // Byte by byte: nothing past the reply line is ever taken off the stream.
    let mut line = Vec::new();
    let mut b = [0u8; 1];
    loop {
        match s.read(&mut b).await {
            Ok(0) | Err(_) if line.is_empty() => return HelloOutcome::Absent,
            Ok(0) => return HelloOutcome::Refused("rapp-daemon closed the connection mid-reply".into()),
            Ok(_) if b[0] == b'\n' => break,
            Ok(_) if line.len() >= MAX_LINE => return HelloOutcome::Refused("reply too long".into()),
            Ok(_) => line.push(b[0]),
            Err(e) => return HelloOutcome::Refused(format!("read reply: {e}")),
        }
    }
    let text = String::from_utf8_lossy(&line);
    match decode_line::<Response>(&text) {
        Ok(r) if r.ok => HelloOutcome::Ready(HelloLink { _stream: s }),
        Ok(r) => HelloOutcome::Refused(r.error.unwrap_or_else(|| "refused".into())),
        Err(_) => HelloOutcome::Refused(format!("bad reply: {text}")),
    }
}

/// A reply to [`request`] longer than this is not the daemon's (a status reply is well under it).
const MAX_REPLY: u64 = 64 * 1024;

/// One blocking request/reply on a fresh connection (updates, status). Each read and write gives
/// up after `timeout`. Errors are short Chinese phrases for the update screen.
pub fn request(sock: &Path, req: &Request, timeout: Duration) -> Result<Response, String> {
    use std::io::{BufRead, Read, Write};
    let mut s = std::os::unix::net::UnixStream::connect(sock).map_err(|_| "连不上 rapp-daemon".to_string())?;
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    s.write_all(encode_line(req).as_bytes()).map_err(|_| "发不出请求给 rapp-daemon".to_string())?;
    let mut line = Vec::new();
    std::io::BufReader::new(s.take(MAX_REPLY + 1))
        .read_until(b'\n', &mut line)
        .map_err(|_| "rapp-daemon 没有回应".to_string())?;
    if line.last() != Some(&b'\n') {
        return Err("rapp-daemon 的回应不完整".into());
    }
    decode_line::<Response>(&String::from_utf8_lossy(&line)).map_err(|_| "rapp-daemon 的回应看不懂".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    #[tokio::test]
    async fn hello_absent_socket_is_immediate() {
        let d = tempfile::tempdir().unwrap();
        let t = Instant::now();
        let out = hello(&d.path().join("none.sock"), Duration::from_secs(2), Duration::from_secs(10)).await;
        assert!(matches!(out, HelloOutcome::Absent));
        assert!(t.elapsed() < Duration::from_millis(100), "{:?}", t.elapsed());
    }

    #[tokio::test]
    async fn hello_refused_connection_is_absent() {
        // A socket file nobody listens on (old daemon gone): ECONNREFUSED.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.sock");
        drop(std::os::unix::net::UnixListener::bind(&p).unwrap());
        let t = Instant::now();
        assert!(matches!(hello(&p, Duration::from_secs(2), Duration::from_secs(10)).await, HelloOutcome::Absent));
        assert!(t.elapsed() < Duration::from_millis(100));
    }

    #[tokio::test]
    async fn hello_ready() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.sock");
        let l = UnixListener::bind(&p).unwrap();
        let daemon = tokio::spawn(async move {
            let (s, _) = l.accept().await.unwrap();
            let mut r = BufReader::new(s);
            let mut line = String::new();
            r.read_line(&mut line).await.unwrap();
            assert_eq!(line, "{\"cmd\":\"hello\"}\n");
            r.get_mut().write_all(b"{\"ok\":true}\n").await.unwrap();
            // The link stays open until the service drops it.
            let mut rest = Vec::new();
            r.read_to_end(&mut rest).await.unwrap();
        });
        let link = match hello(&p, Duration::from_secs(2), Duration::from_secs(10)).await {
            HelloOutcome::Ready(link) => link,
            HelloOutcome::Absent => panic!("absent"),
            HelloOutcome::Refused(e) => panic!("refused: {e}"),
        };
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!daemon.is_finished(), "link must stay open while held");
        drop(link);
        tokio::time::timeout(Duration::from_secs(2), daemon).await.expect("daemon sees EOF").unwrap();
    }

    #[tokio::test]
    async fn hello_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.sock");
        let l = UnixListener::bind(&p).unwrap();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            s.write_all(b"{\"ok\":false,\"error\":\"owner only\"}\n").await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        match hello(&p, Duration::from_secs(2), Duration::from_secs(10)).await {
            HelloOutcome::Refused(e) => assert_eq!(e, "owner only"),
            _ => panic!("expected Refused"),
        }
    }

    #[tokio::test]
    async fn hello_timeout() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.sock");
        let l = UnixListener::bind(&p).unwrap();
        tokio::spawn(async move {
            let (_s, _) = l.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(10)).await;
        });
        // Connected, then no answer: give up after the reply wait, not the connect timeout.
        let t = Instant::now();
        assert!(matches!(hello(&p, Duration::from_secs(1), Duration::from_secs(3)).await, HelloOutcome::Absent));
        let e = t.elapsed();
        assert!(e >= Duration::from_secs(3) && e < Duration::from_secs(8), "{e:?}");
    }

    #[tokio::test]
    async fn hello_waits_past_connect_timeout_for_reply() {
        // The daemon answers only once prelogin is stopped, which can take longer than connecting.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.sock");
        let l = UnixListener::bind(&p).unwrap();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            tokio::time::sleep(Duration::from_millis(1500)).await;
            s.write_all(b"{\"ok\":true}\n").await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        match hello(&p, Duration::from_secs(1), Duration::from_secs(10)).await {
            HelloOutcome::Ready(_) => {}
            HelloOutcome::Absent => panic!("gave up at the connect timeout"),
            HelloOutcome::Refused(e) => panic!("refused: {e}"),
        }
    }

    #[test]
    fn reply_wait_covers_the_daemon_stopping_prelogin() {
        // `rapp-daemon` stops prelogin with a 2 s grace, then waits up to KILL_WAIT after SIGKILL.
        let stop = Duration::from_secs(2) + rapp_svc_macos::prelogin_child::KILL_WAIT;
        assert!(HELLO_REPLY_WAIT > stop, "{HELLO_REPLY_WAIT:?} <= {stop:?}");
        assert_eq!(rapp_svc_macos::daemon::DaemonOpts::production().stop_grace, Duration::from_secs(2));
    }
}
