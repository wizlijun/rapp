//! Asking another device, the same from the service and the embedded hub: for its shares
//! (`shares_of`), for a forward to one of its ports (`open`) and for a lease of one (`lease`,
//! `unlease`), through an `Outbound`.

use std::path::Path;
use std::time::Duration;

use rapp_conn::dial::{MaybeSent, NotReached, Outbound, Target, Via};
use rapp_conn::Pipe;
use rapp_net::msg::Op;
use rapp_wire::{Fp, Key};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::carry::number;

#[derive(Debug, Clone, PartialEq)]
pub enum PipeErr {
    /// The name does not mean a device.
    UnknownName,
    /// This device has no relay key set.
    NoKey,
    /// The device cannot be reached (`offline` or `unknown id`).
    Offline,
    /// The other device does not know the request (an older version).
    Old,
    /// A request that goes out once may have arrived, and no reply came: it is not sent again.
    Unsure,
    /// The other device's own error text: `not shared`, `not allowed`, `refused`, `limit`, ...
    Refused(String),
    /// Anything else that went wrong on the way.
    Other(String),
}

impl PipeErr {
    pub fn as_str(&self) -> &str {
        match self {
            PipeErr::Old => "old version",
            PipeErr::UnknownName => "unknown name",
            PipeErr::NoKey => "no key",
            PipeErr::Offline => "offline",
            PipeErr::Unsure => "unsure",
            PipeErr::Refused(s) | PipeErr::Other(s) => s,
        }
    }
}

/// One entry of `local/hosts.json` (the hub's `hosts::Host`, without what is not needed here).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct KnownHost {
    pub id: String,
    pub name: String,
    /// LAN addresses already known; may be empty.
    #[serde(default)]
    pub lan: Vec<String>,
    /// The fingerprint of the device's key, once seen.
    #[serde(default)]
    pub fp: Option<Fp>,
    /// The name `hosts.json` saved, when the center's name stands in its place (`known_hosts`): a
    /// device can still be asked for by the name it had.
    #[serde(skip)]
    pub saved_name: Option<String>,
}

/// Every entry of `<home>/hosts.json`; empty when the file is missing or unreadable. A device
/// renamed in the center service goes by that name (`center_names`), as everywhere in the app;
/// the name `hosts.json` saved when it was added only when the center has none.
pub fn known_hosts(home: &Path) -> Vec<KnownHost> {
    let mut hosts: Vec<KnownHost> = rapp_net::config::read_json(&home.join("hosts.json")).ok().flatten().unwrap_or_default();
    let names = center_names(home);
    for h in &mut hosts {
        if let Some(n) = names.get(&h.id).filter(|n| **n != h.name) {
            h.saved_name = Some(std::mem::replace(&mut h.name, n.clone()));
        }
    }
    hosts
}

/// The names the center service keeps for devices, by id, as this device's app last heard them
/// (`<home>/device-names.json`, the app's `DeviceNames` cache: `{"store","names":{"<id>":{"name","at"}}}`).
/// Empty when there is no such file or it cannot be read; a blank name is no name.
pub fn center_names(home: &Path) -> std::collections::HashMap<String, String> {
    let v: Value = std::fs::read(home.join("device-names.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v["names"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(id, e)| Some((id.clone(), e["name"].as_str()?.trim().to_string())))
                .filter(|(_, n)| !n.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// The IDs of the devices in `<home>/hosts.json`; None when the file is missing or unreadable
/// (which is not the same as a list with no device in it).
pub fn known_ids(home: &Path) -> Option<Vec<String>> {
    let hosts: Option<Vec<KnownHost>> = rapp_net::config::read_json(&home.join("hosts.json")).ok().flatten();
    hosts.map(|hosts| hosts.into_iter().map(|h| h.id).collect())
}

/// The road to other devices: the `Outbound` that dials them, the home whose `hosts.json` knows
/// their LAN addresses and keys, and the relay and key as set now.
pub struct Way<'a> {
    pub out: &'a Outbound,
    pub home: &'a Path,
    pub relay: Option<&'a str>,
    /// None: no key is set, and nothing is dialed.
    pub key: Option<&'a Key>,
}

/// Sends `op` to the device `id`: the pipe, the reply, the path it went by (`lan`, `direct` or
/// `relay`) and the device's fingerprint.
pub async fn request(way: &Way<'_>, id: &str, op: &Op) -> Result<(Pipe, Value, &'static str, Fp), PipeErr> {
    request_heard(way, id, op).await.0
}

/// `request`, and what the failure says the relay answered about the device: `unknown id` or `offline` (both are
/// `PipeErr::Offline`). None: it succeeded, or failed for another reason, or nothing came from the relay. Without
/// `way.relay`, an `offline` is the LAN's, not the relay's.
pub async fn request_heard(way: &Way<'_>, id: &str, op: &Op) -> (Result<(Pipe, Value, &'static str, Fp), PipeErr>, Option<&'static str>) {
    let Some(key) = way.key else { return (Err(PipeErr::NoKey), None) };
    let known = known_hosts(way.home).into_iter().find(|h| h.id == id);
    let (lan, fp) = known.map(|h| (h.lan, h.fp)).unwrap_or_default();
    let to = Target { id, lan: &lan, known: fp };
    let via = Via { relay: way.relay, key };
    match way.out.request(&via, &to, op).await {
        Ok(sent) => (Ok((sent.pipe, sent.reply, sent.path, sent.fp)), None),
        Err(e) => match e.downcast_ref::<NotReached>() {
            Some(n) => (Err(PipeErr::Offline), Some(n.0)),
            None if e.downcast_ref::<MaybeSent>().is_some() => (Err(PipeErr::Unsure), None),
            None => (Err(PipeErr::Other(e.to_string())), None),
        },
    }
}

/// Opens a forward to `port` of the device `id`. The pipe carries the port's bytes; the second
/// value is the path it goes by.
pub async fn open(way: &Way<'_>, id: &str, port: u16) -> Result<(Pipe, &'static str), PipeErr> {
    open_reply(way, id, port).await.map(|(pipe, _, path)| (pipe, path))
}

/// `open`, with the device's reply (a KVM share's carries its addresses).
pub async fn open_reply(way: &Way<'_>, id: &str, port: u16) -> Result<(Pipe, Value, &'static str), PipeErr> {
    let (pipe, reply, path, _) = request(way, id, &Op::Forward { port }).await?;
    answer(&reply)?;
    Ok((pipe, reply, path))
}

/// The `kvm_udp` stream of the KVM share on `port` of the device `id` (`kvm::serve_udp` at the other end).
pub async fn open_udp(way: &Way<'_>, id: &str, port: u16) -> Result<Pipe, PipeErr> {
    let (pipe, reply, _, _) = request(way, id, &Op::KvmUdp { port }).await?;
    answer(&reply)?;
    Ok(pipe)
}

/// The shares the device `id` offers this one: the `shares` array of its reply.
pub async fn shares_of(way: &Way<'_>, id: &str) -> Result<Value, PipeErr> {
    let (_, reply, _, _) = request(way, id, &Op::ListShares).await?;
    answer(&reply)?;
    Ok(reply["shares"].clone())
}

/// A port of another device this one may use for a link tapped there: the share number the
/// sharer gave it, and whether it is a lease (a temporary share) or a share that was there.
#[derive(Debug, Clone, PartialEq)]
pub struct Leased {
    pub port: u16,
    pub number: Option<u16>,
    pub temp: bool,
}

/// The sharer answers lease requests: its `list_shares` reply says so.
pub fn capable(reply: &Value) -> bool {
    reply["lease"] == true
}

/// What an item of the reply to a lease request says: Some(true) a lease was made (or joined),
/// Some(false) a share that was there already is used as it is; None, nothing: the sharer read
/// the request as a plain share.
pub fn echoed(entry: &Value) -> Option<bool> {
    match &entry["lease"] {
        Value::Object(_) => Some(true),
        Value::Bool(false) => Some(false),
        _ => None,
    }
}

/// How long a lease (`lease`: dial, `list_shares`, `share`) is waited for, by the service and the
/// embedded hub alike. The app waits a little longer, so that this bound is the one that answers.
pub const LEASE_WAIT: Duration = Duration::from_secs(12);

/// Leases `port` (speaking `proto`) of the device `id` for a link tapped on it, from the
/// terminal `term` when there is one. Nothing that changes the sharer is sent before its
/// `list_shares` says it knows leases (`Old` otherwise); a port it offers this device already
/// is used as it is. A sharer that answers the request without the lease took it for a plain
/// share: it is taken back, and the answer is `Old`.
pub async fn lease(way: &Way<'_>, id: &str, port: u16, proto: &str, term: Option<&str>) -> Result<Leased, PipeErr> {
    let (_, reply, _, _) = request(way, id, &Op::ListShares).await?;
    if let Some(there) = offered(&reply, port)? {
        return Ok(there);
    }
    let lease = term.map_or_else(|| json!({}), |t| json!({"term": t}));
    let op = Op::Share { ports: json!([port]), note: None, allow: Value::Null, proto: Some(proto.into()), lease: Some(lease) };
    let (_, reply, _, _) = request(way, id, &op).await?;
    match granted(&reply, port)? {
        Some(leased) => Ok(leased),
        None => {
            let _ = request(way, id, &Op::Unshare { port: json!(port), lease: true }).await;
            Err(PipeErr::Old)
        }
    }
}

/// Takes this device off the lease of `port` of the device `id`: whether it was on it.
pub async fn unlease(way: &Way<'_>, id: &str, port: u16) -> Result<bool, PipeErr> {
    let (_, reply, _, _) = request(way, id, &Op::Unshare { port: json!(port), lease: true }).await?;
    if reply["ok"] != true {
        return Err(reply_err(&reply));
    }
    Ok(reply["was"] == true)
}

/// What a `list_shares` reply says about leasing `port`: a refusal says why; a sharer from
/// before leases is `Old`; a port offered this device already is used as it is; None: to be
/// asked for.
fn offered(reply: &Value, port: u16) -> Result<Option<Leased>, PipeErr> {
    if reply["ok"] != true {
        return Err(reply_err(reply));
    }
    if !capable(reply) {
        return Err(PipeErr::Old);
    }
    let items = reply["shares"].as_array().map(Vec::as_slice).unwrap_or_default();
    let item = items.iter().find(|s| s["port"].as_u64() == Some(port.into()));
    Ok(item.map(|s| Leased { port, number: number(s), temp: s["lease"] == true }))
}

/// What the reply to a lease request says: a refusal says why; None: no word on the lease.
fn granted(reply: &Value, port: u16) -> Result<Option<Leased>, PipeErr> {
    if reply["ok"] != true {
        return Err(reply_err(reply));
    }
    let item = &reply["shared"][0];
    Ok(echoed(item).map(|temp| Leased { port, number: number(item), temp }))
}

/// The error of a refused reply: `Old` when the other device does not know the request.
pub fn reply_err(reply: &Value) -> PipeErr {
    match reply["error"].as_str().unwrap_or("bad reply") {
        "unknown op" | "bad request" => PipeErr::Old,
        e => PipeErr::Refused(e.to_string()),
    }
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
    use rapp_conn::{hello_server, quic_facts, Door, Me, Paired, Role, Tries};
    use rapp_net::line::{read_json, write_json};
    use rapp_net::quic::bi;
    use rapp_wire::tls::{device_server_config, ALPN_DEVICE};
    use rapp_wire::Identity;
    use serde_json::json;
    use std::sync::Arc;
    use std::time::Duration;

    /// SF-261212-18: a device renamed in the center goes by that name; without one, by the name
    /// saved when it was added. A broken or missing cache changes nothing.
    #[test]
    fn known_hosts_go_by_the_center_name() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = json!([{"id": "111111111", "name": "Mac-mini"}, {"id": "222222222", "name": "MacBook"}]);
        std::fs::write(dir.path().join("hosts.json"), hosts.to_string()).unwrap();
        let names = |h: Vec<KnownHost>| h.into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!(names(known_hosts(dir.path())), ["Mac-mini", "MacBook"]);
        std::fs::write(dir.path().join("device-names.json"), "{ not json").unwrap();
        assert_eq!(names(known_hosts(dir.path())), ["Mac-mini", "MacBook"]);
        let cache = json!({"store": "s", "names": {"111111111": {"name": "书房", "at": 1}, "222222222": {"name": "  ", "at": 1}, "333333333": {"name": "x", "at": 1}}});
        std::fs::write(dir.path().join("device-names.json"), cache.to_string()).unwrap();
        assert_eq!(names(known_hosts(dir.path())), ["书房", "MacBook"]);
        let saved: Vec<_> = known_hosts(dir.path()).into_iter().map(|h| h.saved_name).collect();
        assert_eq!(saved, [Some("Mac-mini".to_string()), None]);
        assert_eq!(center_names(dir.path()).get("333333333").map(String::as_str), Some("x"));
        assert_eq!(known_ids(dir.path()), Some(vec!["111111111".to_string(), "222222222".to_string()]));
    }

    #[test]
    fn capable_and_echoed() {
        assert!(capable(&json!({"ok": true, "lease": true, "shares": []})));
        assert!(!capable(&json!({"ok": true, "shares": []})));
        assert_eq!(echoed(&json!({"port": 1, "lease": {}})), Some(true));
        assert_eq!(echoed(&json!({"port": 1, "lease": false})), Some(false));
        assert_eq!(echoed(&json!({"port": 1})), None);
    }

    /// A refused `list_shares` (a device not allowed to ask) says why, not "old version".
    #[test]
    fn a_list_reply_says_what_to_do() {
        let refused = json!({"ok": false, "error": "not supported"});
        assert_eq!(offered(&refused, 1), Err(PipeErr::Refused("not supported".into())));
        assert_eq!(offered(&json!({"ok": false, "error": "unknown op"}), 1), Err(PipeErr::Old));
        assert_eq!(offered(&json!({"ok": true, "shares": [{"port": 1}]}), 1), Err(PipeErr::Old));
        let new = json!({"ok": true, "lease": true, "shares": [{"port": 1, "local": 28001}, {"port": 2, "lease": true}]});
        assert_eq!(offered(&new, 1), Ok(Some(Leased { port: 1, number: Some(28001), temp: false })));
        assert_eq!(offered(&new, 2), Ok(Some(Leased { port: 2, number: None, temp: true })));
        assert_eq!(offered(&new, 3), Ok(None));
    }

    #[test]
    fn a_share_reply_says_whether_the_lease_was_made() {
        let made = json!({"ok": true, "shared": [{"port": 3, "local": 28003, "lease": {"term": "t"}}]});
        assert_eq!(granted(&made, 3), Ok(Some(Leased { port: 3, number: Some(28003), temp: true })));
        let there = json!({"ok": true, "shared": [{"port": 3, "local": 28003, "lease": false}]});
        assert_eq!(granted(&there, 3), Ok(Some(Leased { port: 3, number: Some(28003), temp: false })));
        assert_eq!(granted(&json!({"ok": true, "shared": [{"port": 3}]}), 3), Ok(None));
        assert_eq!(granted(&json!({"ok": false, "error": "not allowed"}), 3), Err(PipeErr::Refused("not allowed".into())));
        assert_eq!(granted(&json!({"ok": false, "error": "unknown op"}), 3), Err(PipeErr::Old));
    }

    #[tokio::test]
    async fn no_key_is_no_key_without_dialing() {
        let dir = tempfile::tempdir().unwrap();
        let identity = std::sync::Arc::new(rapp_wire::Identity::load_or_create(dir.path(), "device").unwrap());
        let ep = rapp_net::quic::client_endpoint(([127, 0, 0, 1], 0).into()).unwrap();
        let out = Outbound::new(ep, identity, "t".into());
        let way = Way { out: &out, home: dir.path(), relay: None, key: None };
        let got = request(&way, "123456789", &Op::ListShares).await.map(|_| ());
        assert_eq!(got.err(), Some(PipeErr::NoKey));
    }

    /// The device welcomes us, and hangs up once it has the request.
    #[tokio::test]
    async fn a_once_request_without_a_reply_is_unsure() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = || rapp_net::quic::client_endpoint(([127, 0, 0, 1], 0).into()).unwrap();
        let (key, id, device) = (Key::new_local(), Identity::generate().unwrap(), endpoint());
        device.set_server_config(Some(device_server_config(&id, &[ALPN_DEVICE]).unwrap()));
        let hosts = json!([{"id": "123456789", "name": "a", "lan": [device.local_addr().unwrap().to_string()]}]);
        std::fs::write(dir.path().join("hosts.json"), hosts.to_string()).unwrap();
        let (theirs, paired) = (Key { relay: key.relay, root: key.root }, Paired::broken(dir.path()));
        tokio::spawn(async move {
            while let Some(incoming) = device.accept().await {
                let conn = incoming.await.unwrap();
                let mut pipe: Pipe = Box::new(bi(conn.accept_bi().await.unwrap()));
                let facts = quic_facts(&conn, &id.fp, Role::Server).unwrap();
                let (me, tries) = (Me { id: "123456789", name: "a", key: Some(&theirs) }, Tries::new());
                let door = Door { password: "", tries: &tries, wrong_delay: Duration::ZERO, generation: 0 };
                hello_server(&mut pipe, &facts, &me, &paired, &door).await.unwrap();
                assert_eq!(read_json(&mut pipe).await.unwrap()["op"], "ping");
                write_json(&mut pipe, &json!({"ok": true})).await.unwrap();
                let mut asked: Pipe = Box::new(bi(conn.accept_bi().await.unwrap()));
                assert_eq!(read_json(&mut asked).await.unwrap()["op"], "term_cmd");
                conn.close(0u32.into(), b"gone");
            }
        });
        let out = Outbound::new(endpoint(), Arc::new(Identity::generate().unwrap()), "t".into());
        let way = Way { out: &out, home: dir.path(), relay: None, key: Some(&key) };
        for (cmd, error) in [("open", PipeErr::Unsure), ("ls", PipeErr::Offline)] {
            let op = Op::TermCmd { cmd: cmd.into(), caller: None, args: json!({}) };
            assert_eq!(request(&way, "123456789", &op).await.map(|_| ()).err(), Some(error), "{cmd}");
        }
        assert_eq!(PipeErr::Unsure.as_str(), "unsure");
    }
}
