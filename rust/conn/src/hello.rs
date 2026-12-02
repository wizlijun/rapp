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
    /// The device id B gave (9 digits, not starting with 0); self-declared and never checked,
    /// for showing a name only. None when B sent none or a malformed one.
    pub id: Option<String>,
    pub fp: Fp,
    /// The device was not in `paired.json` and has just been added to it.
    pub newly: bool,
    /// This time the device got in with the password.
    pub logged_in: bool,
    /// The device proved the key but never gave the password, and asked in as a guest ([`GUEST_CENTER`]): it may
    /// reach this computer's center service only (center spec §11: the relay key is the gate for it). Not added to
    /// `paired.json`.
    pub guest: bool,
}

/// The hello's `guest` value of a device that, when it has not logged in here, would take the center service alone
/// rather than be refused (`password required`). An older A ignores it and refuses as before.
pub const GUEST_CENTER: &str = "center";

/// B's first line. Written without waiting for the reply, so the request can follow at once.
pub async fn send_hello(s: &mut Pipe, f: &Facts, me: &Me<'_>) -> Result<()> {
    send_hello_with(s, f, me, None).await
}

/// `send_hello` that also carries the password of the controlled computer, if one is given.
pub async fn send_hello_with(s: &mut Pipe, f: &Facts, me: &Me<'_>, password: Option<&str>) -> Result<()> {
    write_json(s, &hello_line(f, me, password, false)).await
}

/// `send_hello` from a device's own service (ports, the center service, sink notices): where it has not logged in,
/// it asks to be let in as a guest of the center service ([`GUEST_CENTER`]).
pub async fn send_hello_guest(s: &mut Pipe, f: &Facts, me: &Me<'_>) -> Result<()> {
    write_json(s, &hello_line(f, me, None, true)).await
}

fn hello_line(f: &Facts, me: &Me<'_>, password: Option<&str>, guest: bool) -> Value {
    let mut v = json!({"op": "hello", "name": me.name});
    if !me.id.is_empty() {
        v["id"] = me.id.into();
    }
    if let Some(k) = me.key {
        v["proof"] = proof(&k.trust(), f).into();
    }
    if let Some(p) = password {
        v["password"] = p.into();
    }
    if guest {
        v["guest"] = GUEST_CENTER.into();
    }
    v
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

/// What A needs to check a password: the password, the guess limiter, how long to stall a miss,
/// and the `Paired::generation` read together with the password (a login is added only while
/// the list has not been cleared since, so a password changed meanwhile lets nobody in).
pub struct Door<'a> {
    pub password: &'a str,
    pub tries: &'a Tries,
    pub wrong_delay: Duration,
    pub generation: u64,
}

/// The `bad password` refusal given by the miss that locked the door; `downcast_ref` tells the
/// caller to log the lock. Its text is the same `bad password` B is sent.
#[derive(Debug)]
pub struct LockStarted;

impl std::fmt::Display for LockStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("bad password")
    }
}

impl std::error::Error for LockStarted {}

/// A reads B's hello and answers; a device not yet paired must also give the password.
/// On failure it has already replied with the same text as the error.
pub async fn hello_server(s: &mut Pipe, f: &Facts, me: &Me<'_>, paired: &Paired, door: &Door<'_>) -> Result<Greeted> {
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
    let id = v["id"].as_str().filter(|i| rapp_net::crypto::is_valid_id(i)).map(str::to_string);
    let (mut newly, mut logged_in, mut guest) = (false, false, false);
    if !known {
        if !proof_ok {
            return refuse(s, "not trusted").await;
        }
        // An unreadable list cannot be added to: the key alone has to do.
        if !paired.is_broken() {
            match v["password"].as_str() {
                Some(given) if !given.is_empty() => {
                    match door.tries.judge(given, door.password, Instant::now()) {
                        Pass::Ok => {}
                        miss => {
                            tokio::time::sleep(door.wrong_delay).await;
                            let _ = write_json(s, &err("bad password")).await;
                            if miss == Pass::Locked {
                                return Err(LockStarted.into());
                            }
                            bail!("bad password");
                        }
                    }
                    // The password checked may be one changed since: then it no longer opens the door.
                    if !paired.add_since(&f.peer, &name, id.as_deref(), door.generation)? {
                        return refuse(s, "bad password").await;
                    }
                    (newly, logged_in) = (true, true);
                }
                // No password: the center service alone (center spec §11), when that is what was asked for.
                _ if v["guest"] == GUEST_CENTER => guest = true,
                _ => return refuse(s, "password required").await,
            }
        }
    }
    if let (true, Some(id)) = (known, id.as_deref()) {
        // A failed write only means the id is not remembered this time.
        let _ = paired.set_id(&f.peer, id);
    }
    let mut reply = json!({"id": me.id, "name": me.name});
    if let Some(k) = me.key {
        reply["proof"] = Value::String(proof(&k.trust(), f));
    }
    write_json(s, &ok(reply)).await?;
    Ok(Greeted { name, id, fp: f.peer, newly, logged_in, guest })
}

async fn refuse(s: &mut Pipe, why: &'static str) -> Result<Greeted> {
    let _ = write_json(s, &err(why)).await;
    bail!(why)
}
