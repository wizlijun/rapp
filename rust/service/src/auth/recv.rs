//! The receiving side (auth spec §3.4): asks the vault's device for this one's pack and keeps it in `local/auth/in/`. Asked
//! again before every command, so a pack taken back is gone at the next one.

use super::store::{self, put_file, private_dir, META, ROOTS};
use super::{expire, fetched, now, own, root, NO_PASS};
use crate::ipc::{device_or_id, Device};
use crate::pipe::{self, PipeErr};
use crate::state::State;
use rapp_net::auth_pack::{self, roots_plus};
use rapp_net::line::{err, ok};
use rapp_net::log::clean_name;
use rapp_net::msg::Op;
use rapp_wire::Fp;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// How long the vault's device has to answer.
const WAIT: Duration = Duration::from_secs(10);
/// The device the last pack came from: its ID and its fingerprint.
const FROM: &str = "from";

/// IPC `auth_get` `{"from"?,"center"?}`: the pack's directory on this device and where each vault port is reached.
///
/// The variables of a pack decide what a command does, so which device they come from is the user's word: `from`, else the
/// pack this device gave itself, else the device of the last pack, known by its fingerprint. Only when there is none of these
/// does `center` count, the vault the center service names, and only if the user has added that device here: whoever has the
/// relay's key can write to the center service, without any device's password.
pub async fn get(state: &Arc<State>, cmd: &Value) -> Value {
    let got = match cmd["from"].as_str() {
        Some(name) => match device_or_id(state, name) {
            Device::Local => own_pack(state),
            Device::Remote(id, name) => fetch(state, &id, &name, None).await,
            Device::Unknown => Err("unknown name".into()),
        },
        None => match own_pack(state) {
            Err(e) if e == NO_PASS => settled(state, cmd["center"].as_str()).await,
            got => got,
        },
    };
    got.map_or_else(|e| err(&e), ok)
}

async fn settled(state: &Arc<State>, center: Option<&str>) -> Result<Value, String> {
    let name_of = |id: &str| pipe::known_hosts(&state.home).into_iter().find(|h| h.id == id).map(|h| h.name);
    let last = std::fs::read_to_string(root(state).join(FROM)).unwrap_or_default();
    if let Some((id, fp)) = last.trim().split_once(' ').and_then(|(id, fp)| Some((id, fp.parse::<Fp>().ok()?))) {
        return fetch(state, id, &name_of(id).unwrap_or_else(|| id.into()), Some(fp)).await;
    }
    let id = center.ok_or("no vault")?;
    let name = name_of(id).ok_or_else(|| format!("unconfirmed: {id}"))?;
    fetch(state, id, &name, None).await
}

/// `roots-plus.pem` for a pack with this `ca.pem`.
fn roots(ca: Option<&str>) -> Result<String, String> {
    roots_plus(&auth_pack::ROOTS.map(Path::new), ca.unwrap_or("")).ok_or_else(|| "no roots".into())
}

fn failed(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// The pack this device gave itself: it is the vault's, and reaches it directly.
fn own_pack(state: &State) -> Result<Value, String> {
    let auth = root(state);
    let _one = state.auth.lock();
    let mut pack = expire(state).into_iter().find(|p| p.fp.is_none()).ok_or(NO_PASS)?;
    let dir = store::path(&auth, &pack);
    let files = store::files(&auth, &pack).map_err(failed)?;
    put_file(&dir.join(ROOTS), Some(&roots(files.ca.as_deref())?)).map_err(failed)?;
    fetched(state, &mut pack);
    let ports: Vec<Value> = pack.ports.iter().map(|p| json!({"port": p, "addr": format!("127.0.0.1:{p}")})).collect();
    Ok(json!({"self": true, "dir": dir, "ports": ports}))
}

/// Asks the device `id` for this one's pack; with `known`, only that device's answer counts.
async fn fetch(state: &Arc<State>, id: &str, name: &str, known: Option<Fp>) -> Result<Value, String> {
    if id == own(state).0 {
        return Err(NO_PASS.into());
    }
    let dir = root(state).join("in");
    let (reply, fp) = match tokio::time::timeout(WAIT, pipe::set(state, id, &Op::AuthGet)).await {
        Ok(Ok(got)) => got,
        Ok(Err(e)) => {
            let why = refusal(e);
            // Only the device it came from can say that it is no longer good.
            if why == NO_PASS && have(&root(state))["id"] == id {
                let _one = state.auth.lock();
                store::remove(&dir).map_err(failed)?;
            }
            return Err(why);
        }
        Err(_) => return Err(PipeErr::Offline.as_str().into()),
    };
    if known.is_some_and(|k| k != fp) {
        return Err("other device".into());
    }
    let text = |k: &str| reply[k].as_str();
    let env = text("env").ok_or("bad pack")?;
    let needs = auth_pack::parse(env).map_err(|_| "bad pack")?.ports();
    let until = reply["until"].as_u64().ok_or("bad pack")?;
    let roots = roots(text("ca"))?;
    let number = |port: u16| reply["ports"].as_array()?.iter().find(|p| p["port"] == port).and_then(|p| crate::sharing::port_of(&p["local"]));
    let wants: Vec<(u16, Option<u16>)> = needs.into_iter().map(|p| (p, number(p))).collect();
    let locals = crate::maps::ensure_all(state, id, &wants).await;
    let mut ports = Vec::new();
    for ((port, _), local) in wants.iter().zip(locals) {
        ports.push(json!({"port": port, "addr": format!("localhost:{}", local.ok_or("no local port")?)}));
    }

    let _one = state.auth.lock();
    let meta = json!({"id": id, "name": clean_name(name), "fetched": now(), "until": until});
    let keep = || {
        private_dir(&root(state))?;
        private_dir(&dir)?;
        for (file, t) in [("env", Some(env)), ("ca.pem", text("ca")), ("keys", text("keys")), (ROOTS, Some(&roots)), (META, Some(&meta.to_string()))] {
            put_file(&dir.join(file), t)?;
        }
        put_file(&root(state).join(FROM), Some(&format!("{id} {fp}")))
    };
    keep().map_err(failed)?;
    Ok(json!({"self": false, "dir": dir, "ports": ports}))
}

/// Why there is none, for the command line. What broke on the way is all the same to its user: the vault is not reached.
fn refusal(e: PipeErr) -> String {
    match e {
        PipeErr::Other(why) if !matches!(why.as_str(), "password required" | "bad password" | "not trusted" | "host key mismatch") => PipeErr::Offline.as_str().into(),
        e => e.as_str().into(),
    }
}

/// The pack in `in/`: where it came from and its times. Null when there is none.
pub fn have(auth: &Path) -> Value {
    let dir = auth.join("in");
    if !dir.join("env").exists() {
        return Value::Null;
    }
    rapp_net::config::read_json(&dir.join(META)).ok().flatten().unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_broke_on_the_way_is_offline_and_what_was_said_stays() {
        let refused = |e: &str| rapp_ports::reply_err(&err(e));
        for (e, means) in [
            (refused("unknown op"), "old version"),
            (refused("no pass"), "no pass"),
            (refused("not shared: 5"), "not shared: 5"),
            (PipeErr::Other("no reply".into()), "offline"),
            (PipeErr::Other("password required".into()), "password required"),
            (PipeErr::Other("host key mismatch".into()), "host key mismatch"),
            (PipeErr::NoKey, "no key"),
        ] {
            assert_eq!(refusal(e), means);
        }
    }
}
