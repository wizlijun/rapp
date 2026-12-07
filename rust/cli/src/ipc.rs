//! The service's local IPC: JSON lines, the token line first, over the Unix socket `<local>/ipc.sock`
//! when it is there and answers (a program in a sandbox may reach nothing else), else over TCP 127.0.0.1.
//! The token and the port are read again on every connect: the service changes the token each time it starts.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

/// The two halves of a connection, whichever way it is made.
pub type Reader = BufReader<Box<dyn AsyncRead + Send + Unpin>>;
pub type Writer = Box<dyn AsyncWrite + Send + Unpin>;

const DEFAULT_IPC_PORT: u16 = 22029;

/// The service cannot be reached, or did not answer in time.
#[derive(Debug)]
pub struct Gone;

fn local_dir() -> PathBuf {
    match std::env::var_os("RAPP_LOCAL").filter(|v| !v.is_empty()) {
        Some(dir) => dir.into(),
        None => rapp_net::config::local(&rapp_net::config::home()),
    }
}

/// The local IPC's port: `ports.json` (where the service is now: macOS moves it when it is
/// taken), then `service.json`, then 22029. A stale `ports.json` finds nobody, or a service whose
/// token is not ours: both read as the service not running.
fn ipc_port(local: &Path) -> u16 {
    ["ports.json", "service.json"].iter().find_map(|f| ipc_port_in(&local.join(f))).unwrap_or(DEFAULT_IPC_PORT)
}

fn ipc_port_in(path: &Path) -> Option<u16> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["ipc_port"].as_u64())
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p != 0)
}

/// A connection with the token line already sent: the socket if it answers, else TCP.
async fn connect() -> Option<(Reader, Writer)> {
    let local = local_dir();
    let token = std::fs::read_to_string(local.join("ipc.token")).ok()?;
    let first = format!("{}\n", json!({"token": token.trim()}));
    #[cfg(unix)]
    if let Ok(sock) = tokio::net::UnixStream::connect(local.join("ipc.sock")).await {
        // Once it is connected, an error is the answer: no other way is tried.
        let (r, mut w) = sock.into_split();
        w.write_all(first.as_bytes()).await.ok()?;
        return Some((BufReader::new(Box::new(r)), Box::new(w)));
    }
    let tcp = TcpStream::connect(("127.0.0.1", ipc_port(&local))).await.ok()?;
    let (r, mut w) = tcp.into_split();
    w.write_all(first.as_bytes()).await.ok()?;
    Some((BufReader::new(Box::new(r)), Box::new(w)))
}

/// Sends `cmd` and reads its one reply line; the stream stays open for what follows (`pipe`).
pub async fn open(cmd: Value) -> Result<(Value, Reader, Writer), Gone> {
    let (mut r, mut w) = connect().await.ok_or(Gone)?;
    w.write_all(format!("{cmd}\n").as_bytes()).await.map_err(|_| Gone)?;
    let mut line = String::new();
    match r.read_line(&mut line).await {
        Ok(n) if n > 0 => {}
        _ => return Err(Gone),
    }
    let v = serde_json::from_str(&line).map_err(|_| Gone)?;
    Ok((v, r, w))
}

/// One command on its own connection, which is closed as soon as the reply is in (the service
/// starts an install once the asking connection is gone). Gone after `wait`.
pub async fn call(cmd: Value, wait: Duration) -> Result<Value, Gone> {
    match tokio::time::timeout(wait, open(cmd)).await {
        Ok(Ok((v, ..))) => Ok(v),
        _ => Err(Gone),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_port_reads_ports_json_then_service_json() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(ipc_port(dir.path()), 22029);
        std::fs::write(dir.path().join("service.json"), r#"{"name":"a","ipc_port":23000}"#).unwrap();
        assert_eq!(ipc_port(dir.path()), 23000);
        // Where the service is now (macOS moves it when taken): this wins.
        std::fs::write(dir.path().join("ports.json"), r#"{"port":22030,"ipc_port":22031}"#).unwrap();
        assert_eq!(ipc_port(dir.path()), 22031);
        // Unreadable, or 0: the next one.
        for bad in ["{ nope", r#"{"port":22030,"ipc_port":0}"#, r#"{"ipc_port":70000}"#] {
            std::fs::write(dir.path().join("ports.json"), bad).unwrap();
            assert_eq!(ipc_port(dir.path()), 23000, "{bad}");
        }
    }
}
