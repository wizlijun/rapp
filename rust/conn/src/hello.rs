//! The first line on a device connection: who is asking, and the proof that both hold the same key.

use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use tokio::io::AsyncRead;
use rapp_net::line::{check as reply_ok, err, ok, read_json, write_json};
use rapp_wire::{Fp, Key};
use serde_json::{json, Value};

use crate::proof::{check, proof, Facts};
use crate::tries::{Pass, Tries};
use crate::{Paired, Pipe};

/// Who we are, as told to the other side.
pub struct Me<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub key: Option<&'a Key>,
}

pub struct Accepted {
    pub id: String,
    pub name: String,
    pub fp: Fp,
    /// The fingerprint differs from the one stored for this host.
    pub changed: bool,
}

pub struct Greeted {
    pub name: String,
    pub fp: Fp,
    /// The device was not in `paired.json` and was added on the strength of the proof.
    pub newly: bool,
    /// This time the device got in with the password.
    pub logged_in: bool,
}

/// B's first line. Written without waiting for the reply, so the request can follow at once.
pub async fn send_hello(s: &mut Pipe, f: &Facts, me: &Me<'_>) -> Result<()> {
    send_hello_with(s, f, me, None).await
}

/// `send_hello` that also carries the password of the controlled computer, if one is given.
pub async fn send_hello_with(s: &mut Pipe, f: &Facts, me: &Me<'_>, password: Option<&str>) -> Result<()> {
    let mut v = json!({"op": "hello", "name": me.name});
    if let Some(k) = me.key {
        v["proof"] = proof(&k.trust(), f).into();
    }
    if let Some(p) = password {
        v["password"] = p.into();
    }
    write_json(s, &v).await
}

/// B reads A's reply to the hello.
pub async fn read_welcome<R: AsyncRead + Unpin>(
    s: &mut R,
    f: &Facts,
    key: Option<&Key>,
    want_id: &str,
    known: Option<&Fp>,
) -> Result<Accepted> {
    let v = reply_ok(read_json(s).await?)?;
    let id = v["id"].as_str().unwrap_or("").to_string();
    if id != want_id {
        bail!("not trusted");
    }
    let known_ok = known == Some(&f.peer);
    let proof_ok = match (key, v["proof"].as_str()) {
        (Some(k), Some(p)) => check(&k.trust(), f, p),
        _ => false,
    };
    if !known_ok && !proof_ok {
        bail!(if known.is_some() { "host key mismatch" } else { "not trusted" });
    }
    Ok(Accepted {
        id,
        name: v["name"].as_str().unwrap_or("").to_string(),
        fp: f.peer,
        changed: !known_ok && known.is_some(),
    })
}

/// A reads B's hello and answers. On failure it has already replied `not trusted`.
pub async fn hello_server(s: &mut Pipe, f: &Facts, me: &Me<'_>, paired: &Paired) -> Result<Greeted> {
    let v = read_json(s).await?;
    let known = paired.contains(&f.peer);
    let proof_ok = match (me.key, v["proof"].as_str()) {
        (Some(k), Some(p)) => check(&k.trust(), f, p),
        _ => false,
    };
    if v["op"] != "hello" || !(known || proof_ok) {
        let _ = write_json(s, &err("not trusted")).await;
        bail!("not trusted");
    }
    let name = v["name"].as_str().unwrap_or("").to_string();
    let newly = !known;
    if newly {
        paired.add(&f.peer, &name)?;
    }
    let mut reply = json!({"id": me.id, "name": me.name});
    if let Some(k) = me.key {
        reply["proof"] = Value::String(proof(&k.trust(), f));
    }
    write_json(s, &ok(reply)).await?;
    Ok(Greeted { name, fp: f.peer, newly, logged_in: false })
}

/// What A needs to check a password: the password, the guess limiter, and how long to stall a miss.
pub struct Door<'a> {
    pub password: &'a str,
    pub tries: &'a Tries,
    pub wrong_delay: Duration,
}

/// A reads B's hello and answers; a device not yet paired must also give the password.
/// On failure it has already replied with the same text as the error.
pub async fn hello_server_gated(s: &mut Pipe, f: &Facts, me: &Me<'_>, paired: &Paired, door: &Door<'_>) -> Result<Greeted> {
    let v = read_json(s).await?;
    if v["op"] != "hello" {
        return refuse(s, "not trusted").await;
    }
    let known = paired.contains(&f.peer) || f.peer == f.me;
    let proof_ok = match (me.key, v["proof"].as_str()) {
        (Some(k), Some(p)) => check(&k.trust(), f, p),
        _ => false,
    };
    let name = v["name"].as_str().unwrap_or("").to_string();
    let (mut newly, mut logged_in) = (false, false);
    if !known {
        if !proof_ok {
            return refuse(s, "not trusted").await;
        }
        // An unreadable list cannot be added to: the key alone has to do.
        if !paired.is_broken() {
            let given = match v["password"].as_str() {
                Some(p) if !p.is_empty() => p,
                _ => return refuse(s, "password required").await,
            };
            if door.tries.judge(given, door.password, Instant::now()) == Pass::Wrong {
                tokio::time::sleep(door.wrong_delay).await;
                return refuse(s, "bad password").await;
            }
            paired.add(&f.peer, &name)?;
            (newly, logged_in) = (true, true);
        }
    }
    let mut reply = json!({"id": me.id, "name": me.name});
    if let Some(k) = me.key {
        reply["proof"] = Value::String(proof(&k.trust(), f));
    }
    write_json(s, &ok(reply)).await?;
    Ok(Greeted { name, fp: f.peer, newly, logged_in })
}

async fn refuse(s: &mut Pipe, why: &'static str) -> Result<Greeted> {
    let _ = write_json(s, &err(why)).await;
    bail!(why)
}
