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

/// The service's `local/`, whole: a relative `RAPP_LOCAL` is from where rapp runs (what is written of it, such as the
/// Host's rules, must not be read from elsewhere).
pub(crate) fn local_dir() -> PathBuf {
    match std::env::var_os("RAPP_LOCAL").filter(|v| !v.is_empty()) {
        Some(dir) => std::path::absolute(&dir).unwrap_or_else(|_| dir.into()),
        None => rapp_net::config::local(&rapp_net::config::home()),
    }
}

/// The token the owner's commands (`connect`, `show_key`, `set_password`, `set_relay`) want beside `ipc.token`'s (SF-261213-31 ①): `cmd` with it, or why it cannot be had.
/// The Host's sandbox does not open `owner.token`: there the answer is that only the person does this.
pub(crate) fn with_owner(cmd: Value) -> Result<Value, String> {
    with_owner_in(cmd, &local_dir())
}

/// [`with_owner`] with the service's `local/` at `local`.
pub(crate) fn with_owner_in(mut cmd: Value, local: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(local.join("owner.token")) {
        Ok(t) if !t.trim().is_empty() => {
            cmd["owner"] = json!(t.trim());
            Ok(cmd)
        }
        Ok(_) => Err(OWNER_ONLY_LINE.into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(OWNER_OLD_SERVICE.into()),
        Err(_) => Err(OWNER_ONLY_LINE.into()),
    }
}

/// [with_owner] or the service said no: in the Host, or what it started.
pub(crate) const OWNER_ONLY_LINE: &str = "这件事只能你自己在 rApp 里或自己的终端里做：它给得出设备密码和钥匙，Host 和它开的程序不能碰";
/// No `owner.token` at all: a service from before it.
pub(crate) const OWNER_OLD_SERVICE: &str = "先升级本机的 rApp 服务";
/// The service's answer to a command only the owner may give, without the owner's token.
pub(crate) const OWNER_REFUSED: &str = "owner only";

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
async fn connect(local: &Path) -> Option<(Reader, Writer)> {
    let token = std::fs::read_to_string(local.join("ipc.token")).ok()?;
    let first = format!("{}\n", json!({"token": token.trim()}));
    #[cfg(unix)]
    if let Ok(sock) = tokio::net::UnixStream::connect(local.join("ipc.sock")).await {
        // Once it is connected, an error is the answer: no other way is tried.
        let (r, mut w) = sock.into_split();
        w.write_all(first.as_bytes()).await.ok()?;
        return Some((BufReader::new(Box::new(r)), Box::new(w)));
    }
    let tcp = TcpStream::connect(("127.0.0.1", ipc_port(local))).await.ok()?;
    let (r, mut w) = tcp.into_split();
    w.write_all(first.as_bytes()).await.ok()?;
    Some((BufReader::new(Box::new(r)), Box::new(w)))
}

async fn send(local: &Path, cmd: Value) -> Result<(Reader, Writer), Gone> {
    let (r, mut w) = connect(local).await.ok_or(Gone)?;
    w.write_all(format!("{cmd}\n").as_bytes()).await.map_err(|_| Gone)?;
    Ok((r, w))
}

async fn reply(r: &mut Reader) -> Option<Value> {
    let mut line = String::new();
    r.read_line(&mut line).await.ok()?;
    let v = serde_json::from_str(&line).ok()?;
    risk_card(&v);
    Some(v)
}

/// What a card marked 外部风险 may not do (external-risk card spec §5), whatever the command: said, and the program ends with 6,
/// as for what only a person may do. With `--json` the object goes to stdout too.
fn risk_card(v: &Value) {
    if v["error"] != RISK_CARD {
        return;
    }
    if std::env::args().take_while(|a| a != "--").any(|a| a == "--json") {
        println!("{}", json!({"ok": false, "error": RISK_CARD, "message": RISK_CARD_LINE}));
    }
    eprintln!("{RISK_CARD_LINE}");
    std::process::exit(6)
}

const RISK_CARD: &str = "risk card";
const RISK_CARD_LINE: &str = "外部风险卡片不能做这件事";

/// Ends the program as [`risk_card`] does when it runs in a card marked 外部风险: for a command that does not go through the
/// service (`rapp ctx`). Anything else, the service not running included, goes on.
pub async fn risk_check() {
    let _ = call(json!({"cmd": "risk_check"}), Duration::from_secs(5)).await;
}

/// Sends `cmd` and reads its one reply line; the stream stays open for what follows (`pipe`).
pub async fn open(cmd: Value) -> Result<(Value, Reader, Writer), Gone> {
    let (mut r, w) = send(&local_dir(), cmd).await?;
    let v = reply(&mut r).await.ok_or(Gone)?;
    Ok((v, r, w))
}

/// [`call`] for a command that may be done without a word: Gone only when the service never had the whole command; None when
/// it has it and gave no reply. `wait` is for all of it. The sending side stays open meanwhile: closed, it says that nobody
/// waits any more.
pub async fn ask(cmd: Value, wait: Duration) -> Result<Option<Value>, Gone> {
    ask_at(&local_dir(), cmd, wait).await
}

async fn ask_at(local: &Path, cmd: Value, wait: Duration) -> Result<Option<Value>, Gone> {
    let start = std::time::Instant::now();
    // Cut off halfway, the service has no command.
    let (mut r, _w) = tokio::time::timeout(wait, send(local, cmd)).await.map_err(|_| Gone)??;
    Ok(tokio::time::timeout(wait.saturating_sub(start.elapsed()), reply(&mut r)).await.ok().flatten())
}

/// One command on its own connection, which is closed as soon as the reply is in (the service
/// starts an install once the asking connection is gone). Gone after `wait`.
pub async fn call(cmd: Value, wait: Duration) -> Result<Value, Gone> {
    call_at(&local_dir(), cmd, wait).await
}

/// [`call`] to the service whose `local/` is `local`.
pub async fn call_at(local: &Path, cmd: Value, wait: Duration) -> Result<Value, Gone> {
    call_why(local, cmd, wait).await.map_err(|_| Gone)
}

/// Why a call got no answer: nobody listens (no token, nothing at the socket or port), or somebody does and said nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum Silence {
    NoOne,
    Hung,
}

/// [`call_at`] that says which kind of nothing it met.
pub async fn call_why(local: &Path, cmd: Value, wait: Duration) -> Result<Value, Silence> {
    let connected = std::sync::atomic::AtomicBool::new(false);
    let asked = async {
        let (mut r, mut w) = connect(local).await.ok_or(Silence::NoOne)?;
        connected.store(true, std::sync::atomic::Ordering::Relaxed);
        w.write_all(format!("{cmd}\n").as_bytes()).await.map_err(|_| Silence::Hung)?;
        reply(&mut r).await.ok_or(Silence::Hung)
    };
    match tokio::time::timeout(wait, asked).await {
        Ok(v) => v,
        Err(_) if connected.load(std::sync::atomic::Ordering::Relaxed) => Err(Silence::Hung),
        Err(_) => Err(Silence::NoOne),
    }
}

/// The data root of the service that answers: the one above the `local/` its token was read from.
pub fn data_root() -> Option<std::path::PathBuf> {
    let local = std::path::absolute(local_dir()).ok()?;
    local.parent().filter(|root| rapp_net::config::local(root) == local).map(std::path::PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ask_is_over_in_time_whether_the_command_went_or_not() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("ipc.token"), "tok").unwrap();
        // Connections are taken by the system; nobody reads them.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        std::fs::write(dir.path().join("ports.json"), json!({"ipc_port": l.local_addr().unwrap().port()}).to_string()).unwrap();
        let ask = |text: String| {
            let asked = ask_at(dir.path(), json!({"cmd": text}), Duration::from_millis(300));
            async { tokio::time::timeout(Duration::from_secs(10), asked).await.expect("it is over") }
        };
        assert!(matches!(ask("x".into()).await, Ok(None)), "it has the command");
        // Winsock may take a send of any size whole, read or not.
        #[cfg(unix)]
        assert!(matches!(ask("x".repeat(64 << 20)).await, Err(Gone)), "it never had it whole");
    }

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
