//! Another computer keeps a document from now on (live documents step 3 spec §11, the phone's side, §12.3). Only the person
//! does it, on a phone, while the computer that has it cannot be asked: \`doc_where\` asks the others whether they have the same
//! one, \`doc_switch\` has one take it, and from then on what waits for the first one goes there instead, and the app is sent
//! there when it opens the first one (\`doc_moved\`). The first one hears of it the next time it can be asked.
//!
//! \`<local>/docs-moved.json\`: \`[{"from":{"id","name","addr","path"},"to":{…},"at","rev","n","told"}]\`, one for each document
//! that was moved away from where it was; \`told\`: its first device knows.

use crate::docs::roused;
use crate::docs_out::{self, version, Key, Target, NO_TERM};
use crate::link::{Refused, BESIDE};
use crate::res::{asked, why};
use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_conn::res::store;
use rapp_docs::diff::compare;
use rapp_net::config::write_private;
use rapp_net::msg::{DocFrom, DocHome, DocTo, Op};
use rapp_net::res_addr;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{sleep, timeout};

/// So many other computers are asked, each for so long (§11.3); the text of one that has it comes in so long.
const MOST_ASKED: usize = 8;
const FIND_WAIT: Duration = Duration::from_secs(5);
const TEXT_WAIT: Duration = Duration::from_secs(10);
/// What is told of one that has it besides how much it differs: its parts, when they are not more than this as JSON.
const MOST_PARTS: usize = 256 * 1024;
/// The waits before the first device is tried again, the last one from then on.
const WAITS: [u64; 6] = [5, 15, 30, 60, 120, 300];
const TELL_WAIT: Duration = Duration::from_secs(10);
/// The answer of a device to a write of a document that is kept on another one now.
pub(crate) const MOVED: &str = "moved";
/// The device it is on is taken to be away when it does not answer in so long (§11.1).
const PING_WAIT: Duration = Duration::from_secs(3);
/// A move of a move of … is followed so far.
const CHAIN: usize = 8;

/// A document on a device.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
    pub id: String,
    pub name: String,
    pub addr: String,
    pub path: String,
}

impl Place {
    pub(crate) fn key(&self) -> Key {
        (self.id.clone(), rapp_docs::doc_id(&self.path))
    }

    fn term(&self) -> String {
        res_addr::parse(&self.addr).map_or_else(|| NO_TERM.into(), |(_, t, _)| t)
    }

    pub(crate) fn target(&self) -> Target {
        Target { device: self.id.clone(), addr: self.addr.clone(), term: self.term(), path: self.path.clone() }
    }
}

/// One move.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Switch {
    pub from: Place,
    pub to: Place,
    /// When (Unix ms).
    pub at: u64,
    /// The version of the first one that the phone had then.
    #[serde(default)]
    pub rev: String,
    #[serde(default)]
    pub n: u64,
    #[serde(default)]
    pub told: bool,
}

fn file(home: &Path) -> PathBuf {
    home.join("docs-moved.json")
}

/// The moves there were; none when the file is not there, or cannot be read.
pub(crate) fn load(home: &Path) -> Vec<Switch> {
    std::fs::read(file(home)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(home: &Path, list: &[Switch]) -> Result<()> {
    write_private(&file(home), &serde_json::to_vec(list)?)?;
    Ok(())
}

/// Where the document \`key\` is now, when it was moved: the last move of its chain, and where it went.
pub(crate) fn now_at(list: &[Switch], key: &Key) -> Option<(Switch, Place)> {
    let first = list.iter().find(|s| s.from.key() == *key)?;
    let mut to = first.to.clone();
    for _ in 0..CHAIN {
        match list.iter().find(|s| s.from.key() == to.key()) {
            Some(next) if next.to.key() != *key => to = next.to.clone(),
            _ => break,
        }
    }
    Some((first.clone(), to))
}

/// The move that brought the document \`key\` where it is.
pub(crate) fn came_from(list: &[Switch], key: &Key) -> Option<Switch> {
    list.iter().find(|s| s.to.key() == *key).cloned()
}

/// What runs for the moves: telling the first devices, and how much they changed since.
#[derive(Default)]
pub(crate) struct State {
    task: Mutex<Option<AbortHandle>>,
    /// Goes up when there is something new to tell.
    kick: watch::Sender<u64>,
    /// How many parts the first device changed since the move, by the document it went to; None: not known yet.
    behind: Mutex<HashMap<Key, usize>>,
    /// The documents whose first device is being asked that now.
    asking: Mutex<std::collections::HashSet<Key>>,
}

impl State {
    pub(crate) fn stop(&self) {
        if let Some(t) = self.task.lock().unwrap().take() {
            t.abort();
        }
    }

    pub(crate) fn behind(&self, key: &Key) -> Option<usize> {
        self.behind.lock().unwrap().get(key).copied()
    }
}

/// Starts telling the first devices what they do not know yet; called as the hub starts and when its home changes.
pub(crate) fn start(hub: &Arc<Hub>) {
    let state = &hub.docs_out.moved;
    let mut task = state.task.lock().unwrap();
    if let Some(t) = task.take() {
        t.abort();
    }
    *task = Some(tokio::spawn(tell(hub.clone())).abort_handle());
}

/// Tells each first device that does not know yet where its document is kept now: whenever it may be there.
async fn tell(hub: Arc<Hub>) {
    let (mut pause, mut wake, mut kick) = (hub.pause_watch(), hub.net.wake.subscribe(), hub.docs_out.moved.kick.subscribe());
    pause.mark_unchanged();
    wake.mark_unchanged();
    let mut fails = 0;
    loop {
        while hub.quiet() {
            if pause.wait_for(|p| !*p).await.is_err() {
                return;
            }
        }
        kick.mark_unchanged();
        // What a cut-off move, or a full disk, left where it was.
        hub.docs_out.resettle(&hub).await;
        let home = hub.at_home().0;
        let h = home.clone();
        let list = tokio::task::spawn_blocking(move || load(&h)).await.unwrap_or_default();
        let mut left = false;
        for s in list.into_iter().filter(|s| !s.told) {
            if hub.folded(&s.from.id) {
                left = true;
                continue;
            }
            let done = match hub.host(&s.from.id) {
                // It is not on the list any more: there is nobody to tell.
                Err(_) => true,
                Ok(host) => {
                    let to = DocTo { device: s.to.id.clone(), name: s.to.name.clone(), path: s.to.path.clone(), at: s.at };
                    let op = Op::DocMoved { term: s.from.term(), path: s.from.path.clone(), to: Some(to) };
                    match timeout(TELL_WAIT, BESIDE.scope(true, hub.request(&host, &op))).await {
                        Ok(Ok(_)) => true,
                        // An older one, or one that will never take it: it is not asked again.
                        Ok(Err(e)) => e.downcast_ref::<Refused>().is_some_and(|r| !later(&r.error)),
                        Err(_) => false,
                    }
                }
            };
            if done {
                let (h, s) = (home.clone(), s.clone());
                let _ = tokio::task::spawn_blocking(move || told(&h, &s)).await;
            } else {
                left = true;
            }
        }
        let wait = if left { Duration::from_secs(WAITS[fails.min(WAITS.len() - 1)]) } else { Duration::MAX };
        fails = if left { fails + 1 } else { 0 };
        tokio::select! {
            _ = sleep(wait.min(Duration::from_secs(24 * 3600))) => {}
            _ = roused(&hub, &mut pause, &mut wake) => fails = 0,
            Ok(()) = kick.changed() => fails = 0,
        }
    }
}

/// What a device says that may be otherwise later.
fn later(said: &str) -> bool {
    matches!(said, "busy" | "full" | "not ready" | "password required" | "bad password" | "password changed" | "not trusted")
        || crate::docs::NOT_NOW.contains(&said)
        || crate::docs::NOT_UP.contains(&said)
        || said.starts_with(crate::docs::WORKER)
}

fn told(home: &Path, s: &Switch) {
    let mut list = load(home);
    for one in list.iter_mut().filter(|o| o.from == s.from && o.at == s.at) {
        one.told = true;
    }
    let _ = save(home, &list);
}

/// Moves what waits for documents that were moved, as far as that was not done: a move that was cut off is done from here.
pub(crate) fn settle(home: &Path) -> Vec<(Key, Target)> {
    load(home).into_iter().map(|s| (s.from.key(), s.to.target())).collect()
}

/// \`doc_where\`, \`doc_switch\` and \`doc_behind\`.
pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    let r = match cmd {
        "doc_where" => where_is(hub, v).await,
        "doc_switch" => switch(hub, v).await,
        _ => behind(hub, v).await,
    };
    Ok(r.unwrap_or_else(|e| json!({"event": cmd, "ok": false, "error": e.to_string()})))
}

/// The copy here of the document \`v\` asks about, as text; None when there is none.
async fn copy_of(hub: &Hub, v: &Value) -> Result<Option<Vec<u8>>> {
    let a = asked(hub, v)?;
    let at = store::local_path(&a.data, a.id, &a.path).map_err(|e| anyhow::anyhow!(e))?;
    Ok(tokio::task::spawn_blocking(move || std::fs::read(at).ok()).await?)
}

/// Which of the other computers have the same document as \`v\`'s (§11.3).
async fn where_is(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let a = asked(hub, v)?;
    let key: Key = (a.id.to_string(), rapp_docs::doc_id(&a.path));
    let count = hub.docs_out.count(&key);
    let unsent = count.waiting + count.stuck;
    let (home_dir, k) = (a.home.clone(), key.clone());
    let more = tokio::task::spawn_blocking(move || docs_out::remembered(&home_dir, &k)).await?;
    let home = more.and_then(|m| serde_json::from_value::<DocHome>(m["home"].clone()).ok());
    let Some(home) = home.filter(|h| h.vault.is_some() || h.git.is_some()) else {
        return Ok(json!({"event":"doc_where","ok":true,"home":null,"there":[],"unsent":unsent}));
    };
    let mine = copy_of(hub, v).await?.map(|b| String::from_utf8_lossy(&b).into_owned());
    let others: Vec<_> = hub.hosts.all().into_iter().filter(|h| h.id != a.id && !hub.folded(&h.id)).take(MOST_ASKED).collect();
    let mut asks = JoinSet::new();
    for (i, host) in others.into_iter().enumerate() {
        let (hub, home, mine) = (hub.clone(), home.clone(), mine.clone());
        asks.spawn(async move { (i, found(&hub, host, home, mine).await) });
    }
    let mut there = vec![];
    while let Some(r) = asks.join_next().await {
        if let Ok((i, Some(one))) = r {
            there.push((i, one));
        }
    }
    there.sort_by_key(|(i, _)| *i);
    let there: Vec<Value> = there.into_iter().map(|(_, v)| v).collect();
    Ok(json!({"event":"doc_where","ok":true,"home":home,"there":there,"unsent":unsent}))
}

/// What \`host\` says of the document \`home\`, and how it differs from \`mine\`; None: it does not have it, or cannot be asked.
async fn found(hub: &Hub, host: crate::hosts::Host, home: DocHome, mine: Option<String>) -> Option<Value> {
    let op = Op::DocFind { home };
    let (_, r, _) = timeout(FIND_WAIT, BESIDE.scope(true, hub.request(&host, &op))).await.ok()?.ok()?;
    let path = r["path"].as_str().filter(|p| !p.is_empty())?.to_string();
    let mut one = json!({"id": host.id, "name": host.name, "path": path, "rev": r["rev"], "n": r["n"], "at": r["at"], "size": r["size"]});
    let get = version(hub, &host, Op::DocGet { term: String::new(), path, rev: String::new() });
    if let (Some(mine), Ok(Ok((_, bytes)))) = (mine, timeout(TEXT_WAIT, get).await) {
        let Ok(c) = tokio::task::spawn_blocking(move || compare(&mine, &String::from_utf8_lossy(&bytes))).await else { return Some(one) };
        one["sum"] = json!(c.sum);
        let parts = json!(c.parts);
        if parts.to_string().len() <= MOST_PARTS {
            one["parts"] = parts;
        }
    }
    Some(one)
}

/// \`doc_switch\`: \`to\` keeps the document \`from\` from now on (§11.4).
async fn switch(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let from_v = json!({"id": v["from"]["id"], "addr": v["from"]["addr"]});
    let a = asked(hub, &from_v)?;
    let to_id = v["to"]["id"].as_str().context("missing to")?.to_string();
    if to_id == a.id {
        bail!("bad_args");
    }
    let to_host = hub.host(&to_id)?;
    let from_host = hub.host(a.id)?;
    let key: Key = (a.id.to_string(), rapp_docs::doc_id(&a.path));
    let home = a.home.clone();
    let h = home.clone();
    let list = tokio::task::spawn_blocking(move || load(&h)).await?;
    let mut to_path = v["to"]["path"].as_str().unwrap_or_default().to_string();
    let back = came_from(&list, &key).filter(|s| s.from.id == to_id && (to_path.is_empty() || s.from.path == to_path));
    if to_path.is_empty() {
        // Back to where it came from.
        to_path = back.as_ref().map(|s| s.from.path.clone()).context("missing path")?;
    }
    // Only while the one it is on cannot be asked (§11.1, N14): else two would keep it, and what is on its way there now
    // would be written on both. Back where it came from it may be while both can be asked (§11.5): then the one it leaves
    // is told first, so that it takes no writes from then on, and what was on its way there is settled before it moves.
    let ping = timeout(PING_WAIT, BESIDE.scope(true, hub.request(&from_host, &Op::Ping))).await;
    let online = matches!(ping, Ok(Ok(_)));
    if online && back.is_none() {
        return Ok(json!({"event":"doc_switch","ok":false,"error":"online"}));
    }
    let at = now_ms();
    let leave = |to: Option<DocTo>| Op::DocMoved { term: a.term.clone(), path: a.path.clone(), to };
    if online {
        let to = DocTo { device: to_id.clone(), name: to_host.name.clone(), path: to_path.clone(), at };
        if let Err(e) = BESIDE.scope(true, hub.request(&from_host, &leave(Some(to)))).await {
            return Ok(json!({"event":"doc_switch","ok":false,"error":why(&e)}));
        }
        if let Err(e) = hub.docs_out.settle_sent(hub, &key).await {
            // It takes writes again, and nothing moved.
            let _ = BESIDE.scope(true, hub.request(&from_host, &leave(None))).await;
            docs_out::send_again(hub, &key);
            return Ok(json!({"event":"doc_switch","ok":false,"error":e}));
        }
    }
    let rev = copy_of(hub, &from_v).await?.map(|b| rapp_docs::rev(&b)).unwrap_or_default();
    let from = DocFrom { device: a.id.into(), name: from_host.name.clone(), path: a.path.clone(), rev: rev.clone(), n: 0 };
    let op = Op::DocTake { term: String::new(), path: to_path.clone(), from };
    let r = match BESIDE.scope(true, hub.request(&to_host, &op)).await {
        Ok((_, r, _)) => r,
        Err(e) => {
            if online {
                let _ = BESIDE.scope(true, hub.request(&from_host, &leave(None))).await;
                docs_out::send_again(hub, &key);
            }
            return Ok(json!({"event":"doc_switch","ok":false,"error":why(&e)}));
        }
    };
    let fits = |s: &&str| res_addr::parse(s).is_some_and(|(d, _, p)| d == to_id && p == to_path);
    let addr = r["addr"].as_str().filter(fits).map_or_else(|| res_addr::format(&to_id, NO_TERM, &to_path), String::from);
    let s = Switch {
        from: Place { id: a.id.into(), name: from_host.name, addr: v["from"]["addr"].as_str().unwrap_or_default().into(), path: a.path.clone() },
        to: Place { id: to_id.clone(), name: to_host.name, addr: addr.clone(), path: to_path },
        at,
        rev,
        n: 0,
        // The one it leaves was told just now.
        told: online,
    };
    let (h, s2) = (home.clone(), s.clone());
    let kept = tokio::task::spawn_blocking(move || {
        let mut list = load(&h);
        // Back where it was: that move is over, and the one there takes it again (its \`doc_take\` says so).
        list.retain(|o| o.from.key() != s2.from.key() && o.from.key() != s2.to.key());
        list.push(s2);
        save(&h, &list)
    });
    kept.await??;
    hub.docs_out.move_doc(hub, &key, s.to.target()).await;
    hub.docs_out.moved.kick.send_modify(|n| *n += 1);
    hub.emit(moved_event(None, &s.from, &s.to, s.at), &None).await;
    Ok(json!({"event":"doc_switch","ok":true,"id":to_id,"addr":addr}))
}

/// \`{"event":"doc_moved","from":{"id","addr"},"to":{"id","name","addr","at"}}\`, for the page \`tag\` when there is one.
pub(crate) fn moved_event(tag: Option<&str>, from: &Place, to: &Place, at: u64) -> Value {
    let mut ev = json!({"event":"doc_moved","from":{"id":from.id,"addr":from.addr},"to":{"id":to.id,"name":to.name,"addr":to.addr,"at":at}});
    if let Some(tag) = tag {
        ev["tag"] = json!(tag);
    }
    ev
}

/// \`doc_behind\`: what the first device changed since the document \`v\` was moved here from it.
async fn behind(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let a = asked(hub, v)?;
    let key: Key = (a.id.to_string(), rapp_docs::doc_id(&a.path));
    let h = a.home.clone();
    let s = tokio::task::spawn_blocking(move || came_from(&load(&h), &key)).await?.context("not moved")?;
    let c = changed_there(hub, &s).await?;
    Ok(json!({"event":"doc_behind","ok":true,"name":s.from.name,"parts":c.parts,"sum":c.sum}))
}

async fn changed_there(hub: &Hub, s: &Switch) -> Result<rapp_docs::diff::Compared> {
    let host = hub.host(&s.from.id)?;
    let get = |rev: &str| version(hub, &host, Op::DocGet { term: s.from.term(), path: s.from.path.clone(), rev: rev.into() });
    let (_, now) = get("").await?;
    let then = if s.rev.is_empty() { now.clone() } else { get(&s.rev).await?.1 };
    Ok(tokio::task::spawn_blocking(move || compare(&String::from_utf8_lossy(&then), &String::from_utf8_lossy(&now))).await?)
}

/// Finds out, once, how much the first device changed of the document \`key\` since it came here by \`s\`: the app hears of it
/// with what more is told of the document.
pub(crate) fn look_back(hub: &Arc<Hub>, key: Key, s: Switch) {
    if !hub.docs_out.moved.asking.lock().unwrap().insert(key.clone()) {
        return;
    }
    let hub = hub.clone();
    tokio::spawn(async move {
        let (mut pause, mut wake) = (hub.pause_watch(), hub.net.wake.subscribe());
        pause.mark_unchanged();
        wake.mark_unchanged();
        let (mut fails, home) = (0, hub.at_home().0);
        // Not when the device is not on the list any more, or this is another account now.
        while hub.host(&s.from.id).is_ok() && hub.at_home().0 == home {
            if !hub.quiet() {
                match timeout(2 * TEXT_WAIT, BESIDE.scope(true, changed_there(&hub, &s))).await {
                    Ok(Ok(c)) => {
                        let n = c.sum.changed + c.sum.added + c.sum.removed;
                        hub.docs_out.moved.behind.lock().unwrap().insert(key.clone(), n);
                        hub.docs_out.poke();
                        break;
                    }
                    // The version of then is gone there: it cannot be said.
                    Ok(Err(e)) if e.to_string() == "gone" => break,
                    _ => {}
                }
            }
            let wait = Duration::from_secs(WAITS[fails.min(WAITS.len() - 1)]);
            fails += 1;
            tokio::select! {
                _ = sleep(wait) => {}
                _ = roused(&hub, &mut pause, &mut wake) => fails = 0,
            }
        }
        hub.docs_out.moved.asking.lock().unwrap().remove(&key);
    });
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: &str, path: &str) -> Place {
        Place { id: id.into(), name: format!("n{id}"), addr: res_addr::format(id, "term:pty:k", path), path: path.into() }
    }

    fn moved(from: Place, to: Place) -> Switch {
        Switch { from, to, at: 1, rev: String::new(), n: 0, told: false }
    }

    #[test]
    fn a_move_of_a_move_is_followed_and_a_round_ends() {
        let (x, a, b) = (place("1", "/x.md"), place("2", "/a.md"), place("3", "/b.md"));
        let list = vec![moved(x.clone(), a.clone()), moved(a.clone(), b.clone())];
        assert_eq!(now_at(&list, &x.key()).map(|(s, to)| (s.from, to)), Some((x.clone(), b.clone())));
        assert_eq!(now_at(&list, &a.key()).map(|(_, to)| to), Some(b.clone()));
        assert_eq!(now_at(&list, &b.key()), None);
        assert_eq!(came_from(&list, &b.key()).map(|s| s.from), Some(a.clone()));
        // Round and round: it ends.
        let round = vec![moved(x.clone(), a.clone()), moved(a.clone(), x.clone())];
        assert_eq!(now_at(&round, &x.key()).map(|(_, to)| to), Some(a));
    }

    #[test]
    fn the_file_is_kept_and_a_bad_one_is_none() {
        let home = tempfile::tempdir().unwrap();
        assert!(load(home.path()).is_empty());
        let list = vec![moved(place("1", "/x.md"), place("2", "/a.md"))];
        save(home.path(), &list).unwrap();
        assert_eq!(load(home.path()), list);
        told(home.path(), &list[0]);
        assert!(load(home.path())[0].told);
        std::fs::write(file(home.path()), "[{").unwrap();
        assert!(load(home.path()).is_empty());
    }
}

