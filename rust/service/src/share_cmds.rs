//! The local IPC `shares`, `share` and `unshare`. With `to` they ask another device through
//! `pipe` and answer in the same shape. `shares` also says where each share is reached from
//! this computer: another device's through a local port (`maps`), this device's own directly.
//! `lease` and `unlease` borrow a port of another device for a link tapped there, and give it back.

use crate::ipc::HOSTS_WAIT;
use crate::pipe::{self, known_hosts, target_id};
use crate::sharing::{self, put_warn, Allow, By};
use crate::shares::{sensitive, Proto};
use crate::state::State;
use rapp_net::line::{err, ok};
use rapp_net::log::clean_name;
use rapp_net::msg::Op;
use rapp_wire::Fp;
use serde_json::{json, Value};
use std::sync::Arc;

/// The device a command's `to` means, when it is not this one: its ID and the name this device
/// gives it (its entry in `hosts.json`, or the ID).
pub(crate) fn target(state: &State, cmd: &Value) -> Result<Option<(String, String)>, Value> {
    let Some(to) = cmd["to"].as_str() else { return Ok(None) };
    let id = target_id(to).ok_or_else(|| err("unknown name"))?;
    if state.cfg.lock().unwrap().id.as_deref() == Some(id.as_str()) {
        return Ok(None);
    }
    let name = known_hosts(&state.home).into_iter().find(|h| h.id == id).map(|h| clean_name(&h.name)).filter(|n| !n.is_empty());
    Ok(Some((id.clone(), name.unwrap_or(id))))
}

/// Sends `op` to the device `id`: its reply and fingerprint, or the error to answer with.
pub(crate) async fn ask_there(state: &State, id: &str, op: &Op) -> Result<(Value, Fp), Value> {
    match tokio::time::timeout(HOSTS_WAIT, pipe::set(state, id, op)).await {
        Ok(Ok(got)) => Ok(got),
        Ok(Err(e)) => Err(err(e.as_str())),
        // Out of time while the way out to the relay fails is that, not the device being away.
        Err(_) => Err(err(crate::relay_out::unreached(state))),
    }
}

/// How a device is shown: this device is `本机`; the device asked is the name this device gives
/// it; any other is the name it gave (made safe to show), or the first 8 hex digits of its
/// fingerprint when it gave none.
pub fn shown(fp: &Fp, me: &Fp, target: Option<(&Fp, &str)>, given: &str) -> String {
    if fp == me {
        return "本机".into();
    }
    if let Some((t, name)) = target {
        if fp == t {
            return name.into();
        }
    }
    let given = clean_name(given);
    if given.is_empty() { fp.short() } else { given }
}

/// `{"fp","name"}` of a device as the panel reads it.
fn device(fp: &Fp, name: String) -> Value {
    json!({"fp": fp.to_string(), "name": name})
}

/// What to type or open on this computer to reach a share of protocol `proto` that is on its
/// `local` port here: `http://localhost:<local>` (likewise `https` and `tcp`), or for SSH
/// `ssh -p <local> localhost`.
pub fn addr(proto: Proto, local: u16) -> String {
    match proto {
        Proto::Ssh => format!("ssh -p {local} localhost"),
        Proto::Kvm => format!("http://localhost:{local}"),
        _ => format!("{}://localhost:{local}", proto.as_str()),
    }
}

/// This device may use a share with this `allow`: it is for every device, or names this one.
fn mine(me: &Fp, allow: &[(Fp, String)]) -> bool {
    allow.is_empty() || allow.iter().any(|(fp, _)| fp == me)
}

/// One row of the `shares` reply; `allow` is what `shown` made of each device. `local` is the
/// port of this computer the share is reached on; None when there is none, and then `addr` is
/// empty.
fn row(me: &Fp, port: u16, proto: Proto, note: &str, allow: Vec<(Fp, String)>, listening: bool, local: Option<u16>) -> Value {
    let mine = mine(me, &allow);
    let allow: Vec<Value> = allow.into_iter().map(|(fp, name)| device(&fp, name)).collect();
    let mut v = json!({
        "port": port, "note": note, "allow": allow, "addr": local.map(|l| addr(proto, l)).unwrap_or_default(),
        "web": proto.web(), "listening": listening, "mine": mine,
    });
    if let Some(local) = local {
        v["local"] = json!(local);
    }
    v
}

/// A device list of the other device's reply (`[{"fp","name"}]`).
fn devices(list: &Value) -> Vec<(Fp, String)> {
    let one = |d: &Value| Some((d["fp"].as_str()?.parse::<Fp>().ok()?, d["name"].as_str().unwrap_or("").to_string()));
    list.as_array().map(|a| a.iter().filter_map(one).collect()).unwrap_or_default()
}

/// The share table of this device, or of the device `to` means.
pub async fn shares(state: &Arc<State>, cmd: &Value) -> Value {
    let me = state.identity.fp;
    let target = match target(state, cmd) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Some((id, name)) = target else {
        let id = state.cfg.lock().unwrap().id.clone();
        let named = |fp: &Fp| shown(fp, &me, None, &pipe::paired_name(state, fp).unwrap_or_default());
        // This device's own shares are reached on their numbers, which it listens on itself.
        let shares: Vec<Value> = sharing::table(state)
            .await
            .into_iter()
            .map(|(s, listening)| {
                let allow = s.allow.iter().map(|fp| (*fp, named(fp))).collect();
                let mut v = row(&me, s.port, s.protocol(), &s.note, allow, listening, s.local);
                v["proto"] = json!(s.protocol().as_str());
                v["proto_auto"] = json!(s.proto_auto);
                if s.temp() {
                    v["lease"] = json!(true);
                }
                if let Some(kind) = &s.kind {
                    v["kind"] = json!(kind);
                }
                if state.own.taken(s.port) {
                    v["taken"] = json!(true);
                }
                if let Some(r) = state.numbers.renumbered(s.port) {
                    v["renumbered"] = json!({"from": r.from, "with": r.with});
                }
                if let Some(w) = crate::forward::kvm_warn(state, &s) {
                    v["warn"] = json!(w);
                }
                v
            })
            .collect();
        let mut known = vec![device(&me, "本机".into())];
        known.extend(state.paired.list().iter().filter(|(fp, _)| *fp != me).map(|(fp, _)| device(fp, named(fp))));
        let relay = state.relay.lock().unwrap().0;
        return ok(json!({"id": id, "me": me.to_string(), "relay": relay, "shares": shares, "known": known}));
    };
    let listed = state.maps.listed();
    let (reply, tfp) = match ask_there(state, &id, &Op::Shares).await {
        Ok(got) => got,
        Err(e) => return e,
    };
    let named = |fp: &Fp, given: &str| shown(fp, &me, Some((&tfp, &name)), given);
    // Each share of theirs: its port, what they said of it, and the devices it is for as shown here.
    let theirs: Vec<_> = reply["shares"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|s| {
            let port = sharing::port_of(&s["port"])?;
            let allow: Vec<(Fp, String)> = devices(&s["allow"]).into_iter().map(|(fp, n)| (fp, named(&fp, &n))).collect();
            Some((port, s, allow))
        })
        .collect();
    let items = reply["shares"].as_array().map(|a| a.as_slice()).unwrap_or_default();
    #[cfg(feature = "full")]
    crate::sink::saw(state, &id, items);
    crate::numbers::saw(state, &id, &name, &numbers(items));
    // A local port for every share this device may use, on its share number when it can (a lease
    // on the sharer's own port number); the ones of shares that are gone, or no longer for this
    // device, are given back first.
    let usable: Vec<(u16, Option<u16>)> =
        theirs.iter().filter(|(_, _, allow)| mine(&me, allow)).map(|(port, s, _)| (*port, number(s))).collect();
    let leases: Vec<u16> = theirs.iter().filter(|(_, s, allow)| mine(&me, allow) && s["lease"] == true).map(|(port, _, _)| *port).collect();
    let before = state.maps.snapshot();
    state.maps.refresh(&id, &usable.iter().map(|(port, _)| *port).collect::<Vec<u16>>(), &leases, listed);
    crate::maps::log_moves(state, &before, "refresh").await;
    let locals = crate::maps::ensure_all(state, &id, &usable).await;
    let local_of = |port: u16| usable.iter().zip(&locals).find(|((p, _), _)| *p == port).and_then(|(_, l)| *l);
    let shares: Vec<Value> = theirs
        .into_iter()
        .map(|(port, s, allow)| {
            let (local, proto) = (local_of(port), protocol(s, port));
            let mut v = row(&me, port, proto, s["note"].as_str().unwrap_or(""), allow, s["listening"] == true, local);
            told(&mut v, s, proto, local, wanted(state, s));
            if s["lease"] == true {
                v["lease"] = json!(true);
            }
            v
        })
        .collect();
    let mut known = vec![device(&me, "本机".into())];
    known.extend(devices(&reply["known"]).into_iter().filter(|(fp, _)| *fp != me).map(|(fp, n)| device(&fp, named(&fp, &n))));
    ok(json!({"id": id, "me": me.to_string(), "shares": shares, "known": known, "old": old(items)}))
}

pub use rapp_ports::{number, numbers};

/// The share number this device takes for an item of another device's table (see
/// `Maps::honoured`); none for a lease, which takes the sharer's own port number instead.
pub fn wanted(state: &State, item: &Value) -> Option<u16> {
    if item["lease"] == true {
        return None;
    }
    state.maps.honoured(number(item))
}

/// What an item of another device's table speaks: what it says, or for a sharer from before
/// protocols what its port suggests.
pub fn protocol(item: &Value, port: u16) -> Proto {
    item["proto"].as_str().and_then(Proto::parse).unwrap_or_else(|| Proto::guess(port))
}

/// Adds to the row `v` of another device's share `item` what the sharer said of its protocol
/// (`proto_auto` true when it did not say: it was guessed), whether it is opened in a browser,
/// and, when this device yielded to another port than the share number it takes (`wanted`, see
/// `Maps::honoured`), that number, so that the row can say why the address differs here.
pub fn told(v: &mut Value, item: &Value, proto: Proto, local: Option<u16>, wanted: Option<u16>) {
    (v["proto"], v["proto_auto"], v["web"]) = (json!(proto.as_str()), json!(item["proto_auto"].as_bool().unwrap_or(true)), json!(proto.web()));
    if let (Some(local), Some(wanted)) = (local, wanted) {
        if local != wanted {
            v["wanted"] = json!(wanted);
        }
    }
    if let Some(kind) = item["kind"].as_str() {
        v["kind"] = json!(kind);
    }
    // A KVM share whose last session found the JetKVM's signaling unknown (rapp-edge design §4).
    if let Some(warn) = item["warn"].as_str() {
        v["warn"] = json!(warn);
    }
}

/// The other device's table is from before protocols: some item does not say its `proto`, so
/// the panel offers no protocol choice for it (an old sharer would ignore one).
fn old(items: &[Value]) -> bool {
    items.iter().any(|s| s.get("proto").is_none())
}

/// The devices of an `allow` as the user knows them: the name each one gave (made safe to show),
/// or the first 8 hex digits of its fingerprint when it gave none.
fn allow_names(state: &State, allow: &[Fp]) -> Vec<String> {
    let name = |fp: &Fp| pipe::paired_name(state, fp).map(|n| clean_name(&n)).filter(|n| !n.is_empty());
    allow.iter().map(|fp| name(fp).unwrap_or_else(|| fp.short())).collect()
}

/// Shares the ports of `cmd` (see `sharing::share`).
pub async fn share(state: &State, cmd: &Value) -> Value {
    match target(state, cmd) {
        Err(e) => return e,
        Ok(Some((id, _))) => {
            let note = cmd["note"].as_str().map(str::to_string);
            let proto = cmd["proto"].as_str().map(str::to_string);
            let op = Op::Share { ports: cmd["ports"].clone(), note, allow: cmd["allow"].clone(), proto, lease: None };
            return match ask_there(state, &id, &op).await {
                Ok((reply, _)) => ok(json!({"shared": reply["shared"]})),
                Err(e) => e,
            };
        }
        Ok(None) => {}
    }
    let done = match sharing::share(state, cmd, Allow::Names, &By::Local) {
        Ok(done) => done,
        Err(e) => return err(&e),
    };
    // Before the reply, so that it gives the address with the protocol detected.
    let shared: Vec<Value> = sharing::settled(state, &done)
        .await
        .iter()
        .map(|s| {
            let (port, allow) = (s.port, &s.allow);
            let proto = s.protocol();
            let mut v = json!({
                "port": port, "proto": proto.as_str(), "proto_auto": s.proto_auto,
                "addr": s.local.map(|l| addr(proto, l)).unwrap_or_default(),
            });
            if let Some(local) = s.local {
                v["local"] = json!(local);
            }
            if !allow.is_empty() {
                v["allow"] = json!(allow_names(state, allow));
            }
            if sensitive(port) {
                put_warn(&mut v);
            }
            v
        })
        .collect();
    ok(json!({"shared": shared}))
}

/// Stops sharing `cmd["port"]` and cuts its forwards that are running.
pub async fn unshare(state: &State, cmd: &Value) -> Value {
    match target(state, cmd) {
        Err(e) => return e,
        Ok(Some((id, _))) => {
            return match ask_there(state, &id, &Op::Unshare { port: cmd["port"].clone(), lease: false }).await {
                Ok((reply, _)) => ok(json!({"was": reply["was"]})),
                Err(e) => e,
            };
        }
        Ok(None) => {}
    }
    match sharing::unshare(state, &cmd["port"], &By::Local) {
        Ok(was) => ok(json!({"was": was})),
        Err(e) => err(&e),
    }
}

/// IPC `lease`: leases `port` (`proto` `http` or `https`) of the device `to` means for a link tapped
/// on it, from its terminal `term` when there is one, and gives it a local port here:
/// `{"port","local","temp"}` (`temp` false: a share that was there already is used). Bounded by
/// `LEASE_WAIT` (`offline`). On this device itself the port is reached as it is.
pub async fn lease(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(port) = sharing::port_of(&cmd["port"]) else { return err("bad port") };
    let Some(proto) = cmd["proto"].as_str().filter(|p| matches!(*p, "http" | "https")) else { return err("bad proto") };
    let id = match there(state, cmd) {
        Err(e) => return e,
        Ok(None) => return ok(json!({"port": port, "local": port, "temp": false})),
        Ok(Some(id)) => id,
    };
    let leased = match tokio::time::timeout(rapp_ports::LEASE_WAIT, pipe::lease(state, &id, port, proto, cmd["term"].as_str())).await {
        Ok(Ok(leased)) => leased,
        Ok(Err(e)) => return err(e.as_str()),
        Err(_) => return err("offline"),
    };
    if let Some(local) = crate::maps::place_lease(state, &id, &leased).await {
        return ok(json!({"port": port, "local": local, "temp": leased.temp}));
    }
    // No port here to reach it on: a lease is given back rather than left to its idle hours.
    state.maps.forget(&id, port);
    if leased.temp {
        let _ = tokio::time::timeout(HOSTS_WAIT, pipe::unlease(state, &id, port)).await;
    }
    err("no local port")
}

/// IPC `unlease`: takes this device off the lease of `port` of the device `to` means
/// (`{"was"}`), and closes the lease map here, whatever the sharer answered: this device is
/// done with it. A map of an ordinary share stays. Without a lease map here nothing is sent and
/// `was` is false: the mark says the sharer took a lease, so it is new enough; an older one would
/// take the request for a plain `unshare` and end an ordinary share.
pub async fn unlease(state: &State, cmd: &Value) -> Value {
    let Some(port) = sharing::port_of(&cmd["port"]) else { return err("bad port") };
    let id = match there(state, cmd) {
        Err(e) => return e,
        Ok(None) => return ok(json!({"was": false})),
        Ok(Some(id)) => id,
    };
    if !state.maps.is_lease(&id, port) {
        return ok(json!({"was": false}));
    }
    let got = tokio::time::timeout(HOSTS_WAIT, pipe::unlease(state, &id, port)).await;
    let before = state.maps.snapshot();
    state.maps.forget(&id, port);
    crate::maps::log_moves(state, &before, "unlease").await;
    match got {
        Ok(Ok(was)) => ok(json!({"was": was})),
        Ok(Err(e)) => err(e.as_str()),
        Err(_) => err("offline"),
    }
}

/// The device `to` means for `lease`/`unlease`, which need one: its ID, or None for this device.
fn there(state: &State, cmd: &Value) -> Result<Option<String>, Value> {
    if !cmd["to"].is_string() {
        return Err(err("unknown name"));
    }
    Ok(target(state, cmd)?.map(|(id, _)| id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_by_protocol() {
        assert_eq!(addr(Proto::Http, 28000), "http://localhost:28000");
        assert_eq!(addr(Proto::Https, 28000), "https://localhost:28000");
        assert_eq!(addr(Proto::Tcp, 28000), "tcp://localhost:28000");
        assert_eq!(addr(Proto::Ssh, 28000), "ssh -p 28000 localhost");
        assert_eq!(addr(Proto::Ssh, 28001), "ssh -p 28001 localhost");
        assert_eq!(addr(Proto::Kvm, 28002), "http://localhost:28002");
    }

    #[test]
    fn a_table_with_an_item_lacking_proto_is_old() {
        assert!(old(&[json!({"port": 8000, "proto": "http"}), json!({"port": 22})]));
        assert!(!old(&[json!({"port": 8000, "proto": "http"})]));
        assert!(!old(&[]));
    }

    #[test]
    fn names_from_the_other_device_are_cleaned() {
        let (x, me, t) = (Fp([1; 32]), Fp([2; 32]), Fp([3; 32]));
        assert_eq!(shown(&x, &me, Some((&t, "gpu1")), "\u{202e}mini\n"), "mini");
        assert_eq!(shown(&x, &me, Some((&t, "gpu1")), ""), x.short());
        assert_eq!(shown(&x, &me, None, "\u{7}\n"), x.short());
        assert_eq!(shown(&x, &me, None, &"a".repeat(200)).chars().count(), rapp_net::log::NAME_MAX);
        assert_eq!(shown(&me, &me, Some((&t, "gpu1")), "x"), "本机");
        assert_eq!(shown(&t, &me, Some((&t, "gpu1")), "whatever"), "gpu1");
    }
}
