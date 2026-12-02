//! The activation entry (spec 2026-12-03 relay multi-user §8.6): the activation page's Worker hands
//! over a new key's hash, sealed with a key only the activation code can give. One JSON line in, one
//! JSON line out, on the TCP port (first byte `{`); no TLS (the Worker's `connect()` cannot pin the
//! relay's self-signed certificate), so the content carries its own protection: the box is
//! authenticated encryption, and the reply's `proof` needs the seal key.

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::hmac;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::audit::Audit;
use crate::config::Cidr;
use crate::limits::{source_key, ConnGuard, Conns, Rate};
use crate::store::{is_user_id, Registry};

/// nonce (12) ‖ ciphertext (32) ‖ tag (16).
pub const BOX_LEN: usize = 60;
/// The whole request line, newline included.
pub const MAX_LINE: usize = 512;
/// From the connection's start to the end of the request line.
pub const LINE_WAIT: Duration = Duration::from_secs(3);

const PER_SOURCE_CONNS: usize = 8;
const TOTAL_CONNS: usize = 64;
const PER_SOURCE_PER_MIN: u32 = 60;
const TOTAL_PER_MIN: u32 = 600;

/// The 32-byte key hash inside `b64` (base64url, no padding), sealed under `seal` with `id` (ASCII) as
/// associated data; None for anything else (bad encoding, wrong length, wrong key, changed bytes).
pub fn open_box(seal: &[u8; 32], id: &str, b64: &str) -> Option<[u8; 32]> {
    let raw = BASE64URL_NOPAD.decode(b64.as_bytes()).ok()?;
    if raw.len() != BOX_LEN {
        return None;
    }
    let (nonce, sealed) = raw.split_at(12);
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, seal).ok()?);
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut buf = sealed.to_vec();
    let plain = key.open_in_place(nonce, Aad::from(id.as_bytes()), &mut buf).ok()?;
    plain.try_into().ok()
}

/// What a successful activation answers with: hex(HMAC-SHA256(seal, "rapp activated/1" ‖ 0 ‖ id)).
pub fn proof(seal: &[u8; 32], id: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, seal);
    let mut ctx = hmac::Context::with_key(&key);
    ctx.update(b"rapp activated/1\0");
    ctx.update(id.as_bytes());
    HEXLOWER.encode(ctx.sign().as_ref())
}

fn reply_err(e: &str) -> Value {
    json!({"ok": false, "error": e})
}

/// The entry's own caps (§8.6): per source and in all, at once and per minute; the allow list.
pub(crate) struct Gate {
    conns: Conns,
    per_source: Rate,
    total: Rate,
    allow: Vec<Cidr>,
}

impl Gate {
    pub(crate) fn new(allow: Vec<Cidr>) -> Gate {
        Gate {
            conns: Conns::new(TOTAL_CONNS, PER_SOURCE_CONNS),
            per_source: Rate::new(PER_SOURCE_PER_MIN),
            total: Rate::new(TOTAL_PER_MIN),
            allow,
        }
    }

    /// Whether `ip` may reach the entry at all (the allow list; empty lets everyone in).
    pub(crate) fn allowed(&self, ip: IpAddr) -> bool {
        self.allow.is_empty() || self.allow.iter().any(|c| c.contains(ip))
    }

    /// A slot for one request from `ip`, or the reason there is none (`busy`).
    pub(crate) fn admit(&self, ip: IpAddr) -> Option<ConnGuard> {
        let now = Instant::now();
        let src = source_key(ip).to_string();
        let slot = self.conns.admit(ip).ok()?;
        (self.per_source.allow(&src, now) && self.total.allow("all", now)).then_some(slot)
    }
}

/// The outcome of one request line, before it is audited.
enum Outcome {
    Ok { tenant: String, reply: Value },
    Invalid,
    Busy,
    Bad,
}

/// Handles one request line.
fn handle(reg: &Registry, line: &[u8]) -> Outcome {
    let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(line) else { return Outcome::Bad };
    if m.len() != 3 || m.get("op").and_then(Value::as_str) != Some("activate") {
        return Outcome::Bad;
    }
    let (Some(id), Some(b)) = (m.get("id").and_then(Value::as_str), m.get("box").and_then(Value::as_str)) else {
        return Outcome::Bad;
    };
    if !is_user_id(id) || b.len() > 128 {
        return Outcome::Bad;
    }
    let Some((tenant, a)) = reg.activation(id) else {
        // The same work as for a real one, so an unknown id answers in about the same time.
        let _ = open_box(&[0u8; 32], id, b);
        return Outcome::Invalid;
    };
    let Some(seal) = HEXLOWER.decode(a.seal.as_bytes()).ok().and_then(|s| <[u8; 32]>::try_from(s).ok()) else {
        return Outcome::Invalid;
    };
    let Some(hash) = open_box(&seal, id, b) else { return Outcome::Invalid };
    match reg.activate(&tenant, id, &HEXLOWER.encode(&hash)) {
        Ok(true) => Outcome::Ok { tenant, reply: json!({"ok": true, "proof": proof(&seal, id)}) },
        Ok(false) => Outcome::Invalid,
        Err(_) => Outcome::Busy,
    }
}

/// Serves one activation connection whose first byte (`{`) has been read; `started` is when it was
/// accepted (the whole line has to arrive within `LINE_WAIT` of it).
pub(crate) async fn serve<S>(mut st: S, first: u8, from: SocketAddr, started: Instant, gate: &Gate, reg: &Registry, audit: &Audit)
where
    S: tokio::io::AsyncRead + AsyncWrite + Unpin,
{
    let Some(_slot) = gate.admit(from.ip()) else {
        audit.event("activate", json!({"result": "busy", "from": from.to_string()}), false);
        return write_line(&mut st, &reply_err("busy")).await;
    };
    let mut line = vec![first];
    let read = async {
        let mut buf = [0u8; MAX_LINE];
        while !line.contains(&b'\n') && line.len() <= MAX_LINE {
            let n = st.read(&mut buf[..MAX_LINE + 1 - line.len()]).await?;
            if n == 0 {
                break;
            }
            line.extend_from_slice(&buf[..n]);
        }
        std::io::Result::Ok(())
    };
    let deadline = started + LINE_WAIT;
    match tokio::time::timeout_at(deadline.into(), read).await {
        Ok(Ok(())) => {}
        _ => return,
    }
    let Some(end) = line.iter().position(|&c| c == b'\n').filter(|&e| e < MAX_LINE) else {
        return write_line(&mut st, &reply_err("bad request")).await;
    };
    let outcome = handle(reg, &line[..end]);
    let from_s = from.to_string();
    let reply = match outcome {
        Outcome::Ok { tenant, reply } => {
            audit.user(&tenant, "activate", json!({"result": "ok", "from": from_s}), true);
            reply
        }
        Outcome::Invalid => {
            audit.event("activate", json!({"result": "invalid", "from": from_s}), false);
            reply_err("invalid")
        }
        Outcome::Busy => reply_err("busy"),
        Outcome::Bad => reply_err("bad request"),
    };
    write_line(&mut st, &reply).await;
}

/// Writes the reply, ends the sending side, then reads what the client still sends (up to 4 KiB,
/// up to 1 s) and drops it: closing with unread input would reset the connection, and the client
/// could lose the reply.
async fn write_line<S: tokio::io::AsyncRead + AsyncWrite + Unpin>(st: &mut S, v: &Value) {
    let mut b = v.to_string().into_bytes();
    b.push(b'\n');
    let sent = tokio::time::timeout(LINE_WAIT, async {
        st.write_all(&b).await?;
        st.shutdown().await
    })
    .await;
    if !matches!(sent, Ok(Ok(()))) {
        return;
    }
    let _ = tokio::time::timeout(Duration::from_secs(1), async {
        let mut sink = [0u8; 512];
        let mut left = 4096usize;
        while left > 0 {
            match st.read(&mut sink).await {
                Ok(0) | Err(_) => break,
                Ok(n) => left = left.saturating_sub(n),
            }
        }
    })
    .await;
}
