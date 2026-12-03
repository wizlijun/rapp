//! The service's local IPC: JSON lines over TCP 127.0.0.1, the token line first. The token and
//! the port are read again on every connect: the service changes the token each time it starts.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;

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

/// A connection with the token line already sent.
async fn connect() -> Option<TcpStream> {
    let local = local_dir();
    let token = std::fs::read_to_string(local.join("ipc.token")).ok()?;
    let mut tcp = TcpStream::connect(("127.0.0.1", ipc_port(&local))).await.ok()?;
    tcp.write_all(format!("{}\n", json!({"token": token.trim()})).as_bytes()).await.ok()?;
    Some(tcp)
}

/// Sends `cmd` and reads its one reply line; the stream stays open for what follows (`pipe`).
pub async fn open(cmd: Value) -> Result<(Value, BufReader<OwnedReadHalf>, OwnedWriteHalf), Gone> {
    let tcp = connect().await.ok_or(Gone)?;
    let (r, mut w) = tcp.into_split();
    w.write_all(format!("{cmd}\n").as_bytes()).await.map_err(|_| Gone)?;
    let mut r = BufReader::new(r);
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
