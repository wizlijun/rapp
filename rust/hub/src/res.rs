//! Files that terminal sessions of other devices hand over (session-resources spec), for an app with no service (iOS,
//! Android): `{"cmd":"res_ls","id","term"}` lists those of a session, `{"cmd":"res_get","id","addr","ask_over"?}` gets one,
//! and `{"cmd":"res_stop","addr"}` breaks that off. Where a file goes, how it gets there and the trace are the service's
//! (`rapp_conn::res`), and so are the words of the errors.

use crate::hosts::Host;
use crate::link::Refused;
use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_conn::res::fetch::{fetch, made_anew, unasked, Giver, Want, BIG};
use rapp_conn::res::{log, store, BROKEN};
use rapp_conn::Pipe;
use rapp_net::line::err;
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// What one `res_get` is stopped by: true once it is to end.
pub(crate) type Stop = Arc<watch::Sender<bool>>;

/// The gets that run, by address.
#[derive(Default)]
pub(crate) struct Gets(Mutex<Vec<(String, Weak<watch::Sender<bool>>)>>);

impl Gets {
    /// For a `res_get` line, what it is stopped by; None for any other line. Called as the line is read: the commands run
    /// side by side, and a `res_stop` behind it must find it.
    pub(crate) fn read(&self, line: &str) -> Option<Stop> {
        let v: Value = serde_json::from_str(line).ok()?;
        if v["cmd"] != "res_get" {
            return None;
        }
        let stop = Stop::new(watch::Sender::new(false));
        let mut gets = self.0.lock().unwrap();
        gets.retain(|(_, s)| s.strong_count() > 0);
        gets.push((v["addr"].as_str().unwrap_or_default().to_string(), Arc::downgrade(&stop)));
        Some(stop)
    }

    fn stop(&self, addr: &str) {
        for s in self.0.lock().unwrap().iter().filter(|(a, _)| a == addr).filter_map(|(_, s)| s.upgrade()) {
            s.send_replace(true);
        }
    }
}

/// Another device, until the get is stopped or the app is in the background.
struct Other<'a> {
    hub: &'a Hub,
    host: Host,
    stop: Stop,
}

impl Giver for Other<'_> {
    /// In the background it cannot be asked (`Hub::request`), so then it is offline.
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        let mut stop = self.stop.subscribe();
        tokio::select! {
            r = self.hub.request(&self.host, op) => r.map(|(s, head, _)| (s, head)).map_err(|e| why(&e)),
            _ = stop.wait_for(|on| *on) => Err(BROKEN.into()),
        }
    }

    /// Nothing here waits for a transfer to end.
    fn moves(&self) {}

    async fn unwanted(&self) {
        let (mut stop, mut hushed) = (self.stop.subscribe(), self.hub.hushed.subscribe());
        tokio::select! {
            _ = stop.wait_for(|on| *on) => {}
            _ = hushed.wait_for(|on| *on) => {}
        }
    }
}

/// The device's refusal, or why it could not be asked (`unasked`). To a host forced onto the relay, the relay's answer
/// comes behind `relay unreachable: `.
fn why(e: &anyhow::Error) -> String {
    if let Some(r) = e.downcast_ref::<Refused>() {
        return r.error.clone();
    }
    for c in e.chain().map(|c| c.to_string()) {
        let said = unasked(c.trim_start_matches("relay unreachable: "));
        if said != "offline" {
            return said.into();
        }
    }
    "offline".into()
}

/// The data root whose private directory `home` is.
fn data_root(home: &Path) -> Option<PathBuf> {
    home.parent().filter(|root| rapp_net::config::local(root) == home).map(PathBuf::from)
}

pub(crate) async fn list(hub: &Hub, v: &Value) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let term = v["term"].as_str().context("missing term")?;
    let reply = match hub.request(&hub.host(id)?, &Op::ResList { term: term.into() }).await {
        Ok((_, r, _)) => made_anew(&r, id, term),
        Err(e) => err(&why(&e)),
    };
    match reply["error"].as_str() {
        None => {
            let mut ev = json!({"event":"res_ls","id":id,"term":term,"items":reply["items"]});
            if let Some(looked) = reply.get("looked") {
                ev["looked"] = looked.clone();
            }
            Ok(ev)
        }
        Some("unknown op") => Ok(json!({"event":"res_ls","id":id,"term":term,"unsupported":true})),
        Some(e) => bail!("{e}"),
    }
}

/// Only the app sends this, for a person's tap: so it always asks as one (`ui`). One line in the trace; none when more than
/// `ask_over` bytes must come: then nothing does, and the answer is `{"event":"res_get","id","big":true,"size"}`.
pub(crate) async fn get(hub: &Hub, v: &Value, stop: Stop) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let addr = v["addr"].as_str().and_then(rapp_net::res_addr::parse).filter(|(d, ..)| d == id && rapp_net::crypto::is_valid_id(d));
    let (_, term, path) = addr.context("bad address")?;
    let host = hub.host(id)?;
    let home = hub.at_home().0;
    let data = data_root(&home).context("no data here")?;
    let (ts, mut moved) = (SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64), 0);
    let r = match store::local_path(&data, id, &path) {
        Ok(dest) => fetch(&data, &dest, &Other { hub, host, stop }, &Want { term: &term, path: &path, ui: true, ask_over: v["ask_over"].as_u64() }, &mut moved).await,
        Err("bad address") => bail!("bad address"),
        Err(e) => err(e),
    };
    if r["error"] == BIG {
        return Ok(json!({"event":"res_get","id":id,"big":true,"size":r["size"]}));
    }
    note(hub, home, data, log::got(ts, Some(id), (&term, &path), true, moved, &r)).await;
    if let Some(e) = r["error"].as_str() {
        bail!("{e}");
    }
    let mut ev = json!({"event":"res_get","id":id});
    for k in ["path", "bytes", "fresh", "stale", "why", "at"] {
        if let Some(x) = r.get(k) {
            ev[k] = x.clone();
        }
    }
    Ok(ev)
}

pub(crate) fn stop(hub: &Hub, v: &Value) -> Result<Value> {
    hub.gets.stop(v["addr"].as_str().context("missing addr")?);
    Ok(json!({"event":"res_stop"}))
}

/// Writes `line` to this device's trace; without an id yet it has none. A failure is one warning without the path and
/// never fails the get.
async fn note(hub: &Hub, home: PathBuf, data: PathBuf, line: Value) {
    let work = move || match rapp_conn::settings::own_id(&home) {
        me if me.is_empty() => Ok(()),
        me => log::write(&data, &me, &line),
    };
    if let Ok(Err(e)) = tokio::task::spawn_blocking(work).await {
        hub.log.event(Lvl::Warn, "res_log_failed", json!({"err": e.kind().to_string()}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;

    #[test]
    fn errors_are_in_the_words_of_the_service() {
        let refused = |e: &str| crate::link::accepted(err(e)).unwrap_err();
        for e in ["gone", "no session", "terminal sessions are off", "unknown op"] {
            assert_eq!(why(&refused(e)), e);
        }
        for e in ["offline: no LAN address answered", "no address: add the host again as id@ip", "relay unreachable: 10.0.0.2:1: timed out", "no reply", "unknown id"] {
            assert_eq!(why(&anyhow!(e.to_string())), "offline", "{e}");
        }
        assert_eq!(why(&crate::pause::Background.into()), "offline");
        // Only a person can do something about these.
        assert_eq!(why(&anyhow!("password required")), "password required");
        assert_eq!(why(&anyhow!("bad key").context("enroll")), "bad key");
        assert_eq!(why(&anyhow!("relay unreachable: relay identity mismatch")), "relay identity mismatch");
    }

    #[test]
    fn the_data_root_is_above_its_private_directory() {
        assert_eq!(data_root(Path::new("/d/rapp/local")), Some("/d/rapp".into()));
        assert_eq!(data_root(Path::new("/d/rapp/local/")), Some("/d/rapp".into()));
        for other in ["/d/rapp", "/", ""] {
            assert_eq!(data_root(Path::new(other)), None, "{other}");
        }
    }

    #[test]
    fn a_stop_is_for_the_gets_of_its_address() {
        let gets = Gets::default();
        let read = |addr: &str| gets.read(&json!({"cmd":"res_get","addr":addr}).to_string()).unwrap();
        let (a, b, again) = (read("a"), read("b"), read("a"));
        assert!(gets.read(r#"{"cmd":"res_stop","addr":"a"}"#).is_none() && gets.read("{").is_none());
        gets.stop("a");
        assert_eq!([&a, &b, &again].map(|s| *s.borrow()), [true, false, true]);
        // One that ended is forgotten, and the next is another.
        drop((a, again));
        assert!(!*read("a").borrow());
        assert_eq!(gets.0.lock().unwrap().len(), 2);
    }
}
