//! The visiting side of port sharing: which device a name means, and asking that device for a
//! port (`open`), for the shares it offers this one (`shares_of`) or for a lease of a port
//! (`lease`, `unlease`), through `Outbound`; the asking itself is `rapp_ports`, shared with the
//! embedded hub.

use rapp_conn::Pipe;
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use rapp_wire::{Fp, Key};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

use crate::pipe_guard::{Answer, Plan};
use crate::state::State;

pub use rapp_ports::{known_hosts, known_ids, KnownHost, Leased, PipeErr};
use rapp_ports::reply_err;

/// The name to show for the paired device `fp`: the center's (`rapp_ports::center_names`) for the
/// id it gave in its hello, as everywhere in the app; else the one `paired.json` saved when it
/// paired. None when neither knows it.
pub fn paired_name(state: &State, fp: &Fp) -> Option<String> {
    let center = state.paired.id_of(fp).and_then(|id| rapp_ports::center_names(&state.home).remove(&id));
    center.or_else(|| state.paired.name_of(fp))
}

/// The device a name means, in this step: the 9-digit ID that is the last label before `.rapp`
/// (or the whole name, when it is just the ID). Anything else is None.
pub fn target_id(name: &str) -> Option<String> {
    let name = name.trim().to_ascii_lowercase();
    let name = name.strip_suffix('.').unwrap_or(&name);
    let labels: Vec<&str> = name.split('.').collect();
    let id = match labels.as_slice() {
        [id] => id,
        [.., id, "rapp"] => id,
        _ => return None,
    };
    (id.len() == 9 && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_string())
}

/// Opens a forward to `port` of the device `name` means. The pipe carries the port's bytes;
/// the second value is the path it goes by (`lan`, `direct` or `relay`).
pub async fn open(state: &State, name: &str, port: u16) -> Result<(Pipe, &'static str), PipeErr> {
    open_reply(state, name, port).await.map(|(pipe, _, path)| (pipe, path))
}

/// `open`, with the device's reply (a KVM share's carries its addresses, `rapp_ports::kvm::addrs`).
pub async fn open_reply(state: &State, name: &str, port: u16) -> Result<(Pipe, Value, &'static str), PipeErr> {
    let (pipe, reply, path, _) = ask(state, name, &Op::Forward { port }).await?;
    answer(&reply)?;
    Ok((pipe, reply, path))
}

/// The shares the device `name` means offers this one: the `shares` array of its reply.
pub async fn shares_of(state: &State, name: &str) -> Result<Value, PipeErr> {
    let (reply, _) = reply_of(state, name, &Op::ListShares).await?;
    answer(&reply)?;
    Ok(reply["shares"].clone())
}

/// `op` to the device `name` means, and its reply as it is (`ok` or not): a refusal may carry more than its error
/// (`set_component`'s `stale` brings the newest item).
pub async fn request(state: &State, name: &str, op: &Op) -> Result<Value, PipeErr> {
    reply_of(state, name, op).await.map(|(reply, _)| reply)
}

/// A `Ping` to the device `name` means: its answer and the path it went by (`rapp doctor --net`).
pub async fn ping(state: &State, name: &str) -> Result<(Value, &'static str), PipeErr> {
    reply_of(state, name, &Op::Ping).await
}

/// `request`, with the stream behind the reply: what follows it is read there, or written. Through the relay it yields to
/// the sessions on this device, as what others fetch from here does; a share's UDP (`kvm_udp`) is a port forward and
/// does not (pace-fair).
pub async fn stream(state: &State, name: &str, op: &Op) -> Result<(Pipe, Value), PipeErr> {
    let (pipe, reply, path, _) = ask(state, name, op).await?;
    Ok((if path == "relay" && stream_paced(op) { state.pacer.wrap(pipe) } else { pipe }, reply))
}

/// Whether what this device writes on a `stream` through the relay shares the pacer's bucket: not for a port forward.
fn stream_paced(op: &Op) -> bool {
    !matches!(op, Op::Forward { .. } | Op::KvmUdp { .. })
}

/// The load of the device `name` means: its `load` reply (`top` passed on). A device that does not know the
/// request is `Old`; any other refusal (`no data`, …) is `Refused`.
pub async fn load_of(state: &State, name: &str, top: bool) -> Result<Value, PipeErr> {
    let (reply, _) = reply_of(state, name, &Op::Load { history: false, top }).await?;
    if reply["ok"] != true {
        return Err(reply_err(&reply));
    }
    Ok(reply)
}

/// Sends a share-table request (`Shares`, `Share`, `Unshare`) to the device `name` means: its
/// reply and its fingerprint. A device that does not know the request is `Old`.
pub async fn set(state: &State, name: &str, op: &Op) -> Result<(Value, Fp), PipeErr> {
    let (_, reply, _, fp) = ask(state, name, op).await?;
    if reply["ok"] != true {
        return Err(reply_err(&reply));
    }
    Ok((reply, fp))
}

/// Leases `port` (speaking `proto`) of the device `name` means for a link tapped there, from its
/// terminal `term` when there is one (see `rapp_ports::lease`).
pub async fn lease(state: &State, name: &str, port: u16, proto: &str, term: Option<&str>) -> Result<Leased, PipeErr> {
    let id = target_id(name).ok_or(PipeErr::UnknownName)?;
    let (relay, key) = road_to(state, &id);
    let way = rapp_ports::Way { out: &state.outbound, home: &state.home, relay: relay.as_deref(), key: key.as_ref() };
    rapp_ports::lease(&way, &id, port, proto, term).await
}

/// Takes this device off the lease of `port` of the device `name` means: whether it was on it.
pub async fn unlease(state: &State, name: &str, port: u16) -> Result<bool, PipeErr> {
    let id = target_id(name).ok_or(PipeErr::UnknownName)?;
    let (relay, key) = road_to(state, &id);
    let way = rapp_ports::Way { out: &state.outbound, home: &state.home, relay: relay.as_deref(), key: key.as_ref() };
    rapp_ports::unlease(&way, &id, port).await
}

/// Sends `op` to the device `name` means, with the relay and key as configured now, as `State::pipe_guard` says
/// (hosts-probe spec §4): not at all when it answers for the device, not through the relay while the device is held; and
/// tells it what came back.
async fn ask(state: &State, name: &str, op: &Op) -> Result<(Pipe, Value, &'static str, Fp), PipeErr> {
    let id = target_id(name).ok_or(PipeErr::UnknownName)?;
    let (relay, key) = road(state);
    let hold = crate::pipe_guard::fail_for(op);
    let relay = match state.pipe_guard.plan_held(&id, relay.is_some(), !op.once(), hold, Instant::now()) {
        Plan::Answered(e) => return Err(e),
        Plan::Send { relay: through } => relay.filter(|_| through),
    };
    let way = rapp_ports::Way { out: &state.outbound, home: &state.home, relay: relay.as_deref(), key: key.as_ref() };
    let (r, said) = rapp_ports::request_heard(&way, &id, op).await;
    let got = r.as_ref().map(|(_, _, path, _)| *path);
    if state.pipe_guard.after(&id, relay.is_some(), got, said, Instant::now()) {
        let mins = rapp_ports::misses::HOLD.as_secs() / 60;
        state.log.event(Lvl::Warn, "relay_hold", json!({"id": id, "mins": mins}));
    }
    r
}

/// `ask` for the reply alone, with its path. The same read-only request to the same device while one is out
/// (`pipe_guard::merges`) takes that one's answer.
async fn reply_of(state: &State, name: &str, op: &Op) -> Answer {
    let alone = || async { ask(state, name, op).await.map(|(_, reply, path, _)| (reply, path)) };
    let Some(id) = target_id(name).filter(|_| crate::pipe_guard::merges(op)) else { return alone().await };
    let key = format!("{id} {}", serde_json::to_string(op).unwrap_or_default());
    let cell = state.pipe_guard.flight(&key);
    let r = cell.get_or_init(alone).await.clone();
    state.pipe_guard.landed(&key, &cell);
    r
}

/// `road` for the device `id`: without the relay while `pipe_guard` holds it (lease and unlease, which ask through
/// `rapp_ports` on their own).
fn road_to(state: &State, id: &str) -> (Option<String>, Option<Key>) {
    let (relay, key) = road(state);
    let open = state.pipe_guard.relay_open(id, relay.is_some(), Instant::now());
    (relay.filter(|_| open), key)
}

/// When the relay's last answer about `id` in this run was `unknown id`: how much longer it is held (None: not yet,
/// that was the first).
pub fn said_unknown(state: &State, id: &str) -> Option<Option<Duration>> {
    state.pipe_guard.said_unknown(id, Instant::now())
}

/// The relay and key as configured now (no key when none is set, or it does not parse).
fn road(state: &State) -> (Option<String>, Option<Key>) {
    let cfg = state.cfg.lock().unwrap();
    (cfg.relay.clone(), cfg.key.as_deref().and_then(|k| k.parse().ok()))
}

/// The other device's `{"ok":false,"error":..}` as `Refused`.
fn answer(reply: &Value) -> Result<(), PipeErr> {
    if reply["ok"] == true {
        return Ok(());
    }
    Err(PipeErr::Refused(reply["error"].as_str().unwrap_or("bad reply").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_forward_from_here_is_not_paced_other_streams_are() {
        assert!(!stream_paced(&Op::KvmUdp { port: 5353 }));
        assert!(!stream_paced(&Op::Forward { port: 8101 }));
        assert!(stream_paced(&Op::WatchTerms));
    }

    #[test]
    fn target_spellings() {
        for ok in ["123456789", "123456789.rapp", "123456789.RAPP", "a.b.123456789.rapp", "123456789.rapp.", " 123456789.rapp "] {
            assert_eq!(target_id(ok).as_deref(), Some("123456789"), "{ok}");
        }
        for bad in ["", "rapp", ".rapp", "gpu1", "gpu1.rapp", "12345678.rapp", "1234567890.rapp", "123456789.com", "123456789.rapp.com"] {
            assert_eq!(target_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_old_device_is_old() {
        for e in ["unknown op", "bad request"] {
            assert_eq!(reply_err(&serde_json::json!({"ok":false,"error":e})), PipeErr::Old, "{e}");
        }
        assert_eq!(reply_err(&serde_json::json!({"ok":false,"error":"policy"})), PipeErr::Refused("policy".into()));
        assert_eq!(PipeErr::Old.as_str(), "old version");
    }

    #[test]
    fn error_texts() {
        assert_eq!(PipeErr::UnknownName.as_str(), "unknown name");
        assert_eq!(PipeErr::NoKey.as_str(), "no key");
        assert_eq!(PipeErr::Offline.as_str(), "offline");
        assert_eq!(PipeErr::Unsure.as_str(), "unsure");
        assert_eq!(PipeErr::Refused("not shared".into()).as_str(), "not shared");
    }

    #[test]
    fn known_hosts_reads_every_entry() {
        let dir = tempfile::tempdir().unwrap();
        let fp = rapp_wire::Identity::generate().unwrap().fp;
        let file = serde_json::json!([
            {"id": "111111111", "name": "a", "password": "", "lan": ["10.0.0.2:22025"], "fp": fp.to_string()},
            {"id": "222222222", "name": "b"},
        ]);
        std::fs::write(dir.path().join("hosts.json"), file.to_string()).unwrap();
        let hosts = known_hosts(dir.path());
        assert_eq!(hosts.len(), 2);
        assert_eq!((hosts[0].id.as_str(), hosts[0].name.as_str()), ("111111111", "a"));
        assert_eq!((hosts[0].lan.clone(), hosts[0].fp), (vec!["10.0.0.2:22025".to_string()], Some(fp)));
        assert_eq!((hosts[1].id.as_str(), hosts[1].lan.is_empty(), hosts[1].fp), ("222222222", true, None));
    }

    #[test]
    fn known_ids_tells_no_list_from_an_empty_one() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(known_ids(dir.path()), None);
        std::fs::write(dir.path().join("hosts.json"), "{ not json").unwrap();
        assert_eq!(known_ids(dir.path()), None);
        std::fs::write(dir.path().join("hosts.json"), "[]").unwrap();
        assert_eq!(known_ids(dir.path()), Some(vec![]));
        std::fs::write(dir.path().join("hosts.json"), r#"[{"id":"111111111","name":"a"}]"#).unwrap();
        assert_eq!(known_ids(dir.path()), Some(vec!["111111111".to_string()]));
    }

    #[test]
    fn known_hosts_is_empty_when_the_file_is_missing_or_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        assert!(known_hosts(dir.path()).is_empty());
        std::fs::write(dir.path().join("hosts.json"), "{ not json").unwrap();
        assert!(known_hosts(dir.path()).is_empty());
        std::fs::write(dir.path().join("hosts.json"), r#"{"id":"1"}"#).unwrap();
        assert!(known_hosts(dir.path()).is_empty());
    }
}
