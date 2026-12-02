//! `probe <host:port> <key> [--wait] [--id <dir>]`: enrolls a device on a relay, pinning the relay's
//! fingerprint from the key, and prints the address the relay saw. With `--wait`, stays connected,
//! prints every push as one JSON line and, when the relay closes, `{"closed":<code>,"reason":"…"}`.
//! With `--id`, the device keeps its identity in `<dir>` (a throwaway one otherwise).

use std::net::ToSocketAddrs;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use rapp_wire::line::read_json;
use rapp_wire::msg::Req;
use rapp_wire::tls::{self, Expect};
use rapp_wire::{Identity, Key};
use serde_json::Value;
use tokio::io::BufReader;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let wait = args.iter().any(|a| a == "--wait");
    let id_dir = args.iter().position(|a| a == "--id").map(|i| args.get(i + 1).cloned());
    let id_dir = match id_dir {
        Some(Some(d)) => Some(d),
        Some(None) => bail!("--id needs a directory"),
        None => None,
    };
    let pos: Vec<&String> =
        args.iter().filter(|a| *a != "--wait" && *a != "--id" && Some(*a) != id_dir.as_ref()).collect();
    let [addr, key] = pos[..] else { bail!("usage: probe <host:port> <key> [--wait] [--id <dir>]") };
    let identity = match &id_dir {
        Some(d) => Identity::load_or_create(std::path::Path::new(d), "probe")?,
        None => Identity::generate()?,
    };
    let addr = addr.to_socket_addrs()?.next().with_context(|| format!("no address for {addr}"))?;
    let parsed: Key = key.parse()?;
    // A relay key starts with the relay fingerprint's prefix: pin the relay to it.
    let pin = parsed.relay.context("not a relay key")?;

    let endpoint = quinn::Endpoint::client(if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }.parse()?)?;
    let cc = tls::client_config(&identity, tls::ALPN_RELAY, Expect::Pin(pin))?;
    let conn = endpoint.connect_with(cc, addr, tls::SNI)?.await.with_context(|| format!("handshake with {addr}"))?;

    let (mut send, recv) = conn.open_bi().await?;
    let join = data_encoding::HEXLOWER.encode(&parsed.join());
    let mut line = serde_json::to_vec(&Req::Enroll { join })?;
    line.push(b'\n');
    send.write_all(&line).await?;
    send.finish()?;
    let reply = read_json(&mut BufReader::new(recv), 64 * 1024).await?;
    if reply["ok"] != true {
        bail!("enroll refused: {}", reply["error"].as_str().unwrap_or("bad reply"));
    }
    println!("enrolled from {}", reply["from"].as_str().unwrap_or("?"));
    if !wait {
        conn.close(0u32.into(), b"probe");
        endpoint.wait_idle().await;
        return Ok(());
    }
    // Pushes: bidirectional ones (answered `ok`) and unidirectional ones (read whole).
    loop {
        tokio::select! {
            bi = conn.accept_bi() => {
                let Ok((mut send, recv)) = bi else { break };
                tokio::spawn(async move {
                    if let Ok(v) = read_json(&mut BufReader::new(recv), 8192).await {
                        println!("{v}");
                        let _ = send.write_all(b"{\"ok\":true}\n").await;
                        let _ = send.finish();
                    }
                });
            }
            uni = conn.accept_uni() => {
                let Ok(mut recv) = uni else { break };
                tokio::spawn(async move {
                    if let Ok(b) = recv.read_to_end(8192).await {
                        if let Ok(v) = serde_json::from_slice::<Value>(b.trim_ascii()) {
                            println!("{v}");
                        }
                    }
                });
            }
        }
    }
    // Let the last push print before the process ends.
    tokio::time::sleep(Duration::from_millis(200)).await;
    if let Some(quinn::ConnectionError::ApplicationClosed(c)) = conn.close_reason() {
        let reason = String::from_utf8_lossy(&c.reason);
        println!("{}", serde_json::json!({"closed": c.error_code.into_inner(), "reason": reason}));
    }
    Ok(())
}
