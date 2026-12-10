//! Local ports for other devices' shares: `localhost:<local>` on this device carries to the
//! `<port>` the device `<id>` shares, by the same road as `rapp pipe` (LAN, direct or relay).
//! Nothing outside rapp is set up for it: no resolver, no hosts file, no address on an interface.
//! The table is kept in `local/maps.json`, so an address stays the same across restarts.
//!
//! A share that has a share number is mapped onto that number, so that one address means the
//! same share on every device; when another program (or another map on its own number) has it
//! here, the map yields to another port and says which number it wanted.
//!
//! A map for a lease (a temporary share of a link tapped on another device, spec 2026-12-10) is
//! marked in memory: it takes the sharer's own port number when free here, so that the link
//! opens as it is; once it listens it never moves (the page open on it would break); and it is
//! not saved, since the refreshes mark it again from the sharer's list.

use rapp_net::config::write_json;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const FILE: &str = "maps.json";
/// The local ports given out: 28000-28999. Below the range the system picks outgoing ports from
/// (Linux from 32768, macOS and Windows from 49152), so a connection of another program does
/// not sit on one of them by chance.
pub const FIRST: u16 = 28000;
pub const COUNT: u16 = 1000;
/// How long a port is asked whether another program already answers on it.
const TAKEN_WAIT: Duration = Duration::from_millis(200);

/// `localhost:<local>` on this device is the `<port>` of the device `<id>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Map {
    pub id: String,
    pub port: u16,
    pub local: u16,
    /// The share number the sharer gave the share (None: a sharer from before numbers). When it
    /// differs from `local` the map yielded, and moves back once the number is free here. Kept
    /// in the file so that a map on its own number is not moved out of the way by another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<u16>,
}

struct Entry {
    map: Map,
    /// One accept loop per loopback address; empty while the port could not be listened on.
    tasks: Vec<JoinHandle<()>>,
}

/// What to do with a listener on `local`: spawn its accept loop. Each connection asks
/// `Maps::target(local)` where it goes, so a map can change ports without a rebind.
pub type Serve<'a> = &'a dyn Fn(TcpListener, u16) -> JoinHandle<()>;

pub struct Maps {
    /// None: `load_readonly`, nothing is ever written.
    path: Option<PathBuf>,
    first: u16,
    count: u16,
    items: Mutex<Vec<Entry>>,
    /// Accept loops of ports a map left, aborted but maybe not yet dropped: their port is still
    /// bound until then, so taking it again waits for them (`closed`).
    closing: Mutex<Vec<JoinHandle<()>>>,
    /// (device, port) of the maps for a lease, each with the `marked` count when it was marked
    /// (0: marked from a device's list). Locked after `items` when both are.
    leases: Mutex<HashMap<(String, u16), u64>>,
    /// How many lease marks were made: a refresh notes it before it fetches a device's list
    /// (`listed`), and does not undo the marks made after that (`refresh`).
    marked: AtomicU64,
}

impl Maps {
    /// `home` is the device's `local/`. A missing file is an empty table. So is an unreadable
    /// one; the second field then carries why, and the first save writes over it (the file only
    /// remembers which port was given to what).
    pub fn load(home: &Path, first: u16, count: u16) -> (Maps, Option<String>) {
        Maps::load_with(home, first, count, false)
    }

    /// `load` for a reader that must not write the owner's data root (the macOS prelogin
    /// instance runs as root): the file is read without following a symlink, and changes stay in
    /// memory only.
    pub fn load_readonly(home: &Path, first: u16, count: u16) -> (Maps, Option<String>) {
        Maps::load_with(home, first, count, true)
    }

    fn load_with(home: &Path, first: u16, count: u16, readonly: bool) -> (Maps, Option<String>) {
        let path = home.join(FILE);
        let (maps, why) = match if readonly { rapp_net::config::read_nofollow(&path) } else { std::fs::read(&path) } {
            Ok(b) => match serde_json::from_slice::<Vec<Map>>(&b) {
                Ok(v) => (v, None),
                Err(e) => (Vec::new(), Some(e.to_string())),
            },
            Err(e) if e.kind() == ErrorKind::NotFound => (Vec::new(), None),
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        let items = maps.into_iter().map(|map| Entry { map, tasks: Vec::new() }).collect();
        (Maps { path: (!readonly).then_some(path), first, count, items: Mutex::new(items), closing: Mutex::default(), leases: Mutex::default(), marked: AtomicU64::new(0) }, why)
    }

    /// The range the local ports are given from: the first one, and how many.
    pub fn range(&self) -> (u16, u16) {
        (self.first, self.count)
    }

    /// The share number `wanted` if this device takes it: only one it could hand out itself.
    /// One outside the range (or 0) would sit on a port the user's own servers may need, so
    /// its sharer is treated as one from before numbers, and no number is said to be wanted.
    pub fn honoured(&self, wanted: Option<u16>) -> Option<u16> {
        wanted.filter(|&w| w != 0 && (self.first..self.first.saturating_add(self.count)).contains(&w))
    }

    /// Marks the map of `port` of the device `id` as one for a lease (`on`), or no longer.
    pub fn set_lease(&self, id: &str, port: u16, on: bool) {
        let key = (id.to_string(), port);
        self.marking(|marks| {
            if on {
                let n = self.marked.fetch_add(1, Ordering::SeqCst) + 1;
                marks.insert(key, n).is_none()
            } else {
                marks.remove(&key).is_some()
            }
        });
    }

    /// The map of `port` of the device `id` is one for a lease.
    pub fn is_lease(&self, id: &str, port: u16) -> bool {
        self.leases.lock().unwrap().contains_key(&(id.to_string(), port))
    }

    /// Noted before a device's list is fetched for `refresh`: the lease marks made so far.
    pub fn listed(&self) -> u64 {
        self.marked.load(Ordering::SeqCst)
    }

    /// Brings the maps of the device `id` in line with its list, fetched after `listed`: only
    /// the maps of `ports` stay, and those of `leases` are the ones for a lease. A lease map
    /// marked after `listed` stays as it is: the list was fetched before that lease was made
    /// (a tap that finished while the list was on its way), so it is not the list's to drop.
    pub fn refresh(&self, id: &str, ports: &[u16], leases: &[u16], listed: u64) {
        let mut items = self.items.lock().unwrap();
        let (later, marks_changed) = {
            let mut marks = self.leases.lock().unwrap();
            let later: HashSet<u16> = marks.iter().filter(|((i, _), &n)| i == id && n > listed).map(|((_, p), _)| *p).collect();
            let before = marks.len();
            marks.retain(|(i, p), _| i != id || leases.contains(p) || later.contains(p));
            let mut changed = marks.len() != before;
            for &p in leases {
                // A mark made after `listed` keeps its count.
                if let std::collections::hash_map::Entry::Vacant(e) = marks.entry((id.to_string(), p)) {
                    e.insert(0);
                    changed = true;
                }
            }
            (later, changed)
        };
        let before = items.len();
        let mut gone = Vec::new();
        items.retain_mut(|e| {
            let stays = e.map.id != id || ports.contains(&e.map.port) || later.contains(&e.map.port);
            if !stays {
                gone.append(&mut e.tasks);
            }
            stays
        });
        if marks_changed || items.len() != before {
            self.save(&items);
        }
        drop(items);
        self.let_go(gone);
    }

    /// Drops the map of `port` of the device `id`, and its lease mark, and stops listening for it.
    pub fn forget(&self, id: &str, port: u16) {
        self.retain(|i, p| i != id || p != port);
    }

    /// Changes the lease marks with `change`, which says whether it changed any; the file is
    /// written again then (a map that became a lease leaves it, one that no longer is returns).
    fn marking(&self, change: impl FnOnce(&mut HashMap<(String, u16), u64>) -> bool) {
        let items = self.items.lock().unwrap();
        let changed = change(&mut self.leases.lock().unwrap());
        if changed {
            self.save(&items);
        }
    }

    /// Every map, in the order they were given out.
    pub fn list(&self) -> Vec<Map> {
        self.items.lock().unwrap().iter().map(|e| e.map.clone()).collect()
    }

    /// Listens for every map read from the file. A map of a device that is not in `known` is
    /// dropped (None: the device list could not be read, so every map stays). The maps whose
    /// port could not be listened on are returned; each gets another port the next time
    /// `ensure` is asked for it.
    pub fn start(&self, known: Option<&[String]>, serve: Serve) -> Vec<Map> {
        let mut items = self.items.lock().unwrap();
        let before = items.len();
        if let Some(known) = known {
            items.retain(|e| known.contains(&e.map.id));
        }
        let mut failed = Vec::new();
        for e in items.iter_mut().filter(|e| e.tasks.is_empty()) {
            match listen(e.map.local) {
                Some(ls) => e.tasks = spawn(ls, e.map.local, serve),
                None => failed.push(e.map.clone()),
            }
        }
        if items.len() != before {
            self.save(&items);
        }
        failed
    }

    /// The local port that carries to `port` of the device `id`, listening; None when the range
    /// has no port left. `wanted` is the share number the sharer gave it: it is taken when free
    /// here, so that the address is the same as on every other device; otherwise the map yields
    /// to a port that is not in `avoid` (numbers in use elsewhere) and not `wanted`. With no
    /// `wanted` (a sharer from before numbers) the map keeps the port it has, or gets the lowest
    /// free one that is not in `avoid`.
    ///
    /// `mine` are the numbers of this device's own shares (also in `avoid`). A `wanted` among
    /// them is one this device listens on for its own share (two sharers gave the same number),
    /// so the map yields straight away: no probe of it, and it is not taken in the moment that
    /// this device is not listening there (a number changing hands).
    #[allow(clippy::too_many_arguments)]
    pub fn ensure(&self, id: &str, port: u16, wanted: Option<u16>, avoid: &[u16], mine: &[u16], serve: Serve) -> Option<u16> {
        let mut items = self.items.lock().unwrap();
        let before: Vec<Map> = items.iter().map(|e| e.map.clone()).collect();
        let mut closing = Vec::new();
        let got = self.place(&mut items, id, port, wanted, avoid, mine, serve, &mut closing);
        if items.len() != before.len() || items.iter().zip(&before).any(|(e, m)| e.map != *m) {
            self.save(&items);
        }
        drop(items);
        self.let_go(closing);
        got
    }

    /// `ensure` on the locked table: the rules in order, the old listeners of a map that moves
    /// put in `closing`.
    #[allow(clippy::too_many_arguments)]
    fn place(&self, items: &mut Vec<Entry>, id: &str, port: u16, wanted: Option<u16>, avoid: &[u16], mine: &[u16], serve: Serve, closing: &mut Vec<JoinHandle<()>>) -> Option<u16> {
        let wanted = self.honoured(wanted);
        let at = items.iter().position(|e| e.map.id == id && e.map.port == port);
        if let Some(i) = at {
            items[i].map.wanted = wanted;
        }
        // A map for a lease: where it listens it stays, whatever the port; else the sharer's own
        // port number when this device neither shares on it nor sees it used, and it is free.
        if self.is_lease(id, port) {
            if let Some(i) = at.filter(|&i| !items[i].tasks.is_empty()) {
                return Some(items[i].map.local);
            }
            let used = mine.contains(&port) || avoid.contains(&port) || items.iter().enumerate().any(|(i, e)| Some(i) != at && e.map.local == port);
            if let Some(ls) = (port != 0 && !used).then(|| listen(port)).flatten() {
                put(items, at, Map { id: id.into(), port, local: port, wanted }, spawn(ls, port, serve), closing);
                return Some(port);
            }
        }
        // This device's own share is on that number (or is about to be): yield without asking.
        if let Some(w) = wanted.filter(|w| !mine.contains(w)) {
            if let Some(i) = at.filter(|&i| items[i].map.local == w && !items[i].tasks.is_empty()) {
                return Some(items[i].map.local);
            }
            let other = (0..items.len()).find(|&i| Some(i) != at && items[i].map.local == w);
            match other {
                // Free here: the map moves to its number.
                None => {
                    if let Some(ls) = listen(w) {
                        let tasks = spawn(ls, w, serve);
                        put(items, at, Map { id: id.into(), port, local: w, wanted }, tasks, closing);
                        return Some(w);
                    }
                }
                // Another map sits on it but it is not that one's number (it yielded there, or
                // got it before numbers): it is moved out of the way, and the map takes over its
                // listeners, which carry for whoever `target` says. Not a map for a lease.
                Some(j) if items[j].map.wanted != Some(w) && !items[j].tasks.is_empty() && !self.is_lease(&items[j].map.id, items[j].map.port) => {
                    if let Some((n, ls)) = self.lowest(items, avoid, Some(w)) {
                        let theirs = std::mem::replace(&mut items[j].tasks, spawn(ls, n, serve));
                        items[j].map.local = n;
                        put(items, at, Map { id: id.into(), port, local: w, wanted }, theirs, closing);
                        return Some(w);
                    }
                }
                // Another map on its own number: two sharers gave the same one, and the clash is
                // theirs to settle. This one yields.
                Some(_) => {}
            }
        }
        // Another program has the number, or there is none: the port the map has, while it
        // still listens there, or the lowest free one.
        if let Some(i) = at.filter(|&i| Some(items[i].map.local) != wanted) {
            let e = &mut items[i];
            if e.tasks.is_empty() {
                if let Some(ls) = listen(e.map.local) {
                    e.tasks = spawn(ls, e.map.local, serve);
                }
            }
            if !e.tasks.is_empty() {
                return Some(e.map.local);
            }
        }
        match self.lowest(items, avoid, wanted) {
            Some((local, ls)) => {
                let tasks = spawn(ls, local, serve);
                put(items, at, Map { id: id.into(), port, local, wanted }, tasks, closing);
                Some(local)
            }
            None => {
                // Another program has its port now, and there is no other: it has none.
                if let Some(i) = at {
                    closing.extend(items.remove(i).tasks);
                }
                None
            }
        }
    }

    /// The lowest port of the range that no map uses, that is not in `avoid` and not `wanted`,
    /// with its listeners.
    fn lowest(&self, items: &[Entry], avoid: &[u16], wanted: Option<u16>) -> Option<(u16, Vec<TcpListener>)> {
        let end = self.first.saturating_add(self.count.saturating_sub(1));
        (self.first..=end)
            .filter(|_| self.count > 0)
            .filter(|n| Some(*n) != wanted && !avoid.contains(n) && !items.iter().any(|e| e.map.local == *n))
            .find_map(|n| Some((n, listen(n)?)))
    }

    /// The map a connection to `local` is for: looked up when it is accepted, so that it goes to
    /// whichever map has the port now. None: no map has it any more.
    pub fn target(&self, local: u16) -> Option<Map> {
        self.items.lock().unwrap().iter().find(|e| e.map.local == local).map(|e| e.map.clone())
    }

    /// Aborts `tasks` and keeps them until they are dropped, for `closed`.
    fn let_go(&self, tasks: Vec<JoinHandle<()>>) {
        if tasks.is_empty() {
            return;
        }
        tasks.iter().for_each(JoinHandle::abort);
        let mut closing = self.closing.lock().unwrap();
        closing.retain(|t| !t.is_finished());
        closing.extend(tasks);
    }

    /// Waits until every listener a map left is closed, so that its port can be taken again.
    /// Whether there was any: none means asking again would change nothing.
    pub async fn closed(&self) -> bool {
        let tasks = std::mem::take(&mut *self.closing.lock().unwrap());
        let any = !tasks.is_empty();
        for t in tasks {
            let _ = t.await;
        }
        any
    }

    /// Drops the maps of the device `id` whose port is not in `ports`, and stops listening for them.
    pub fn keep(&self, id: &str, ports: &[u16]) {
        self.retain(|i, p| i != id || ports.contains(&p));
    }

    /// Drops the maps of every device that is not in `known`.
    pub fn keep_devices(&self, known: &[String]) {
        self.retain(|i, _| known.iter().any(|k| k == i));
    }

    /// Keeps the maps, and the lease marks, of the (device, port) that `keep` says.
    fn retain(&self, keep: impl Fn(&str, u16) -> bool) {
        let mut items = self.items.lock().unwrap();
        let before = items.len();
        let mut gone = Vec::new();
        items.retain_mut(|e| {
            let stays = keep(&e.map.id, e.map.port);
            if !stays {
                gone.append(&mut e.tasks);
            }
            stays
        });
        if items.len() != before {
            self.save(&items);
        }
        self.leases.lock().unwrap().retain(|(i, p), _| keep(i, *p));
        drop(items);
        self.let_go(gone);
    }

    /// Closes every listener and listens again (iOS may take a suspended app's sockets away,
    /// and an accept loop that keeps failing ends). The maps whose port could not be listened
    /// on again are returned, as by `start`.
    pub async fn relisten<F>(&self, serve: &F) -> Vec<Map>
    where
        F: Fn(TcpListener, u16) -> JoinHandle<()> + Sync,
    {
        let tasks: Vec<JoinHandle<()>> = self.items.lock().unwrap().iter_mut().flat_map(|e| e.tasks.drain(..)).collect();
        for t in &tasks {
            t.abort();
        }
        // A task is dropped, and its listener with it, before its handle returns.
        for t in tasks {
            let _ = t.await;
        }
        self.closed().await;
        self.start(None, serve)
    }

    /// Stops listening everywhere; the table and the file stay.
    pub fn stop(&self) {
        for e in self.items.lock().unwrap().iter_mut() {
            e.tasks.drain(..).for_each(|t| t.abort());
        }
    }

    /// Writes the table, without the maps for a lease, nor any map outside the range (one left
    /// on a lease's own number after its mark went): it would be listened on at every start.
    fn save(&self, items: &[Entry]) {
        let leases = self.leases.lock().unwrap();
        let range = self.first..self.first.saturating_add(self.count);
        let maps: Vec<&Map> =
            items.iter().map(|e| &e.map).filter(|m| range.contains(&m.local) && !leases.contains_key(&(m.id.clone(), m.port))).collect();
        // Not saved: the ports are given out again in the same order after a restart, at worst differently.
        if let Some(path) = &self.path {
            let _ = write_json(path, &maps);
        }
    }
}

/// No program answers on `local` of either loopback address. A program listening on every
/// address does not always stop a bind to one of them (macOS), so the port is asked, not bound.
pub fn free(local: u16) -> bool {
    let v4: SocketAddr = (Ipv4Addr::LOCALHOST, local).into();
    let v6: SocketAddr = (Ipv6Addr::LOCALHOST, local).into();
    ![v4, v6].iter().any(|a| std::net::TcpStream::connect_timeout(a, TAKEN_WAIT).is_ok())
}

/// Windows `WSAEACCES` (10013): port excluded/reserved by the system (Hyper-V / WSL / WinNAT).
pub const WSAEACCES: i32 = 10013;

/// True when `e` indicates a Windows system-reserved port range (`WSAEACCES`, 10013).
pub fn is_reserved_port_error(e: &std::io::Error) -> bool {
    e.raw_os_error() == Some(WSAEACCES)
}

/// Short human-readable reason for a local bind failure (probe N1).
pub fn bind_error_reason(e: &std::io::Error) -> &'static str {
    if is_reserved_port_error(e) {
        "端口被系统保留"
    } else if e.kind() == ErrorKind::AddrInUse {
        "端口已被占用"
    } else {
        "无法监听端口"
    }
}

/// Listeners on `local` of both loopback addresses (`localhost` may mean either). None when
/// the port is not free: another program answers on it, holds it on one of the two, or the OS
/// reserved it (`WSAEACCES`, 10013).
pub fn listen(local: u16) -> Option<Vec<TcpListener>> {
    if !free(local) {
        return None;
    }
    let v4: SocketAddr = (Ipv4Addr::LOCALHOST, local).into();
    let v6: SocketAddr = (Ipv6Addr::LOCALHOST, local).into();
    let mut out = vec![bind(v4).ok()?];
    match bind(v6) {
        Ok(l) => out.push(l),
        Err(e) if e.kind() == ErrorKind::AddrInUse || is_reserved_port_error(&e) => return None,
        // No IPv6 loopback on this machine.
        Err(_) => {}
    }
    Some(out)
}

/// Puts `map` with its `tasks` at the end of the table, in place of the entry `at` when there is
/// one; that entry's listeners (on the port it leaves) go to `closing`.
fn put(items: &mut Vec<Entry>, at: Option<usize>, map: Map, tasks: Vec<JoinHandle<()>>, closing: &mut Vec<JoinHandle<()>>) {
    if let Some(i) = at {
        closing.extend(items.remove(i).tasks);
    }
    items.push(Entry { map, tasks });
}

/// The accept loops of `local`'s listeners.
fn spawn(ls: Vec<TcpListener>, local: u16, serve: Serve) -> Vec<JoinHandle<()>> {
    ls.into_iter().map(|l| serve(l, local)).collect()
}

fn bind(addr: SocketAddr) -> std::io::Result<TcpListener> {
    let l = std::net::TcpListener::bind(addr)?;
    l.set_nonblocking(true)?;
    TcpListener::from_std(l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// A `Serve` that counts the connections its listeners accept.
    fn counting(n: Arc<AtomicUsize>) -> impl Fn(TcpListener, u16) -> JoinHandle<()> {
        move |l, _| {
            let n = n.clone();
            tokio::spawn(async move {
                while l.accept().await.is_ok() {
                    n.fetch_add(1, Ordering::SeqCst);
                }
            })
        }
    }

    fn quiet() -> impl Fn(TcpListener, u16) -> JoinHandle<()> {
        counting(Arc::default())
    }

    fn saved(home: &Path) -> Vec<Map> {
        serde_json::from_slice(&std::fs::read(home.join(FILE)).unwrap()).unwrap()
    }

    fn map(id: &str, port: u16, local: u16) -> Map {
        Map { id: id.into(), port, local, wanted: None }
    }

    async fn until(what: &str, pred: impl Fn() -> bool) {
        for _ in 0..200 {
            if pred() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never: {what}");
    }

    fn connects(local: u16) -> bool {
        std::net::TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, local).into(), TAKEN_WAIT).is_ok()
    }

    // Each test has its own ports, so that they can run at the same time.

    #[tokio::test]
    async fn a_map_gets_the_lowest_free_port_and_keeps_it() {
        let home = tempfile::tempdir().unwrap();
        let (maps, why) = Maps::load(home.path(), 29100, 10);
        assert_eq!(why, None);
        let serve = quiet();
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &serve), Some(29100));
        assert_eq!(maps.ensure("111111111", 22, None, &[], &[], &serve), Some(29101));
        assert_eq!(maps.ensure("222222222", 8000, None, &[], &[], &serve), Some(29102));
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &serve), Some(29100));
        let all = vec![map("111111111", 8000, 29100), map("111111111", 22, 29101), map("222222222", 8000, 29102)];
        assert_eq!(maps.list(), all);
        assert_eq!(saved(home.path()), all);
    }

    #[tokio::test]
    async fn relisten_closes_every_listener_and_opens_it_again() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29240, 10);
        let (first, second) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let local = maps.ensure("111111111", 8000, None, &[], &[], &counting(first.clone())).unwrap();
        assert_eq!(maps.relisten(&counting(second.clone())).await, Vec::<Map>::new());
        assert!(connects(local));
        until("accepted by the new listener", || second.load(Ordering::SeqCst) >= 1).await;
        assert_eq!(first.load(Ordering::SeqCst), 0, "the old listener is closed");
        assert_eq!(maps.list(), vec![map("111111111", 8000, local)]);
    }

    #[tokio::test]
    async fn a_connection_to_the_local_port_reaches_the_map() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29110, 10);
        let n = Arc::new(AtomicUsize::new(0));
        let serve = counting(n.clone());
        let local = maps.ensure("111111111", 8000, None, &[], &[], &serve).unwrap();
        assert!(connects(local));
        until("accepted", || n.load(Ordering::SeqCst) == 1).await;
        if std::net::TcpStream::connect_timeout(&(Ipv6Addr::LOCALHOST, local).into(), TAKEN_WAIT).is_ok() {
            until("accepted on ::1", || n.load(Ordering::SeqCst) == 2).await;
        }
    }

    #[tokio::test]
    async fn the_same_ports_after_a_restart() {
        let home = tempfile::tempdir().unwrap();
        let serve = quiet();
        {
            let (maps, _) = Maps::load(home.path(), 29120, 10);
            maps.ensure("111111111", 8000, None, &[], &[], &serve);
            maps.ensure("111111111", 22, None, &[], &[], &serve);
            maps.stop();
        }
        until("ports free again", || !connects(29120) && !connects(29121)).await;
        let (maps, why) = Maps::load(home.path(), 29120, 10);
        assert_eq!(why, None);
        assert_eq!(maps.start(Some(&["111111111".into()]), &serve), vec![]);
        assert!(connects(29120) && connects(29121));
        assert_eq!(maps.ensure("111111111", 22, None, &[], &[], &serve), Some(29121));
        assert_eq!(maps.ensure("111111111", 9000, None, &[], &[], &serve), Some(29122));
    }

    #[tokio::test]
    async fn a_port_another_program_has_is_skipped() {
        let home = tempfile::tempdir().unwrap();
        let _theirs = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 29130)).unwrap();
        let (maps, _) = Maps::load(home.path(), 29130, 10);
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &quiet()), Some(29131));
    }

    #[tokio::test]
    async fn a_port_another_program_has_on_every_address_is_skipped() {
        let home = tempfile::tempdir().unwrap();
        let _theirs = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, 29140)).unwrap();
        let (maps, _) = Maps::load(home.path(), 29140, 10);
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &quiet()), Some(29141));
    }

    #[tokio::test]
    async fn a_map_whose_port_was_taken_while_stopped_moves() {
        let home = tempfile::tempdir().unwrap();
        write_json(&home.path().join(FILE), &vec![map("111111111", 8000, 29150), map("111111111", 22, 29151)]).unwrap();
        let _theirs = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 29150)).unwrap();
        let (maps, _) = Maps::load(home.path(), 29150, 10);
        let serve = quiet();
        assert_eq!(maps.start(Some(&["111111111".into()]), &serve), vec![map("111111111", 8000, 29150)]);
        assert_eq!(maps.ensure("111111111", 22, None, &[], &[], &serve), Some(29151));
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &serve), Some(29152));
        assert_eq!(saved(home.path()), vec![map("111111111", 22, 29151), map("111111111", 8000, 29152)]);
    }

    #[tokio::test]
    async fn keep_drops_the_other_ports_of_the_device_and_frees_them() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29160, 10);
        let serve = quiet();
        maps.ensure("111111111", 8000, None, &[], &[], &serve);
        maps.ensure("111111111", 22, None, &[], &[], &serve);
        maps.ensure("222222222", 22, None, &[], &[], &serve);
        maps.keep("111111111", &[22]);
        let left = vec![map("111111111", 22, 29161), map("222222222", 22, 29162)];
        assert_eq!(maps.list(), left);
        assert_eq!(saved(home.path()), left);
        until("29160 is closed", || !connects(29160)).await;
        assert!(connects(29161) && connects(29162));
        // The freed port is the lowest free one again.
        assert_eq!(maps.ensure("222222222", 8000, None, &[], &[], &serve), Some(29160));
    }

    #[tokio::test]
    async fn devices_that_are_not_known_lose_their_maps() {
        let home = tempfile::tempdir().unwrap();
        write_json(&home.path().join(FILE), &vec![map("111111111", 8000, 29170), map("222222222", 8000, 29171)]).unwrap();
        let (maps, _) = Maps::load(home.path(), 29170, 10);
        let serve = quiet();
        assert_eq!(maps.start(Some(&["222222222".into()]), &serve), vec![]);
        assert_eq!(saved(home.path()), vec![map("222222222", 8000, 29171)]);
        assert!(!connects(29170) && connects(29171));
        maps.ensure("333333333", 1, None, &[], &[], &serve);
        maps.keep_devices(&["333333333".into()]);
        assert_eq!(maps.list(), vec![map("333333333", 1, 29170)]);
        until("29171 is closed", || !connects(29171)).await;
    }

    #[tokio::test]
    async fn every_map_stays_when_the_device_list_cannot_be_read() {
        let home = tempfile::tempdir().unwrap();
        let both = vec![map("111111111", 8000, 29220), map("222222222", 8000, 29221)];
        write_json(&home.path().join(FILE), &both).unwrap();
        let (maps, _) = Maps::load(home.path(), 29220, 10);
        assert_eq!(maps.start(None, &quiet()), vec![]);
        assert_eq!(maps.list(), both);
        assert!(connects(29220) && connects(29221));
    }

    #[tokio::test]
    async fn free_says_whether_something_answers() {
        assert!(free(29230));
        let _theirs = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 29230)).unwrap();
        assert!(!free(29230));
        let (maps, _) = Maps::load(tempfile::tempdir().unwrap().path(), 29231, 7);
        assert_eq!(maps.range(), (29231, 7));
    }

    #[tokio::test]
    async fn a_full_range_gives_none() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29180, 2);
        let serve = quiet();
        assert_eq!(maps.ensure("111111111", 1, None, &[], &[], &serve), Some(29180));
        assert_eq!(maps.ensure("111111111", 2, None, &[], &[], &serve), Some(29181));
        assert_eq!(maps.ensure("111111111", 3, None, &[], &[], &serve), None);
        assert_eq!(maps.ensure("111111111", 2, None, &[], &[], &serve), Some(29181));
        let (none, _) = Maps::load(home.path(), 29190, 0);
        assert_eq!(none.ensure("111111111", 1, None, &[], &[], &serve), None);
        // The end of the port numbers is not run over.
        let (last, _) = Maps::load(tempfile::tempdir().unwrap().path(), 65535, 10);
        let got = last.ensure("111111111", 1, None, &[], &[], &serve);
        assert!(got == Some(65535) || got.is_none(), "{got:?}");
    }

    #[tokio::test]
    async fn an_unreadable_file_is_an_empty_table_and_is_written_over() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(FILE), "{ not json").unwrap();
        let (maps, why) = Maps::load(home.path(), 29200, 10);
        assert!(why.is_some());
        assert_eq!(maps.list(), vec![]);
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &quiet()), Some(29200));
        assert_eq!(saved(home.path()), vec![map("111111111", 8000, 29200)]);
    }

    #[tokio::test]
    async fn stop_closes_every_port_and_keeps_the_table() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29210, 10);
        maps.ensure("111111111", 8000, None, &[], &[], &quiet());
        maps.stop();
        until("29210 is closed", || !connects(29210)).await;
        assert_eq!(saved(home.path()), vec![map("111111111", 8000, 29210)]);
    }

    fn wanting(id: &str, port: u16, local: u16, wanted: u16) -> Map {
        Map { id: id.into(), port, local, wanted: Some(wanted) }
    }

    // The ones below take a share number (`wanted`); 29400-29409 is taken by testkit's share_set.

    #[tokio::test]
    async fn a_wanted_number_is_used_when_free() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29440, 10);
        assert_eq!(maps.ensure("111111111", 8000, Some(29440), &[], &[], &quiet()), Some(29440));
        assert_eq!(saved(home.path()), vec![wanting("111111111", 8000, 29440, 29440)]);
        assert!(connects(29440));
    }

    #[tokio::test]
    async fn a_wanted_number_another_program_has_yields_past_avoided() {
        let home = tempfile::tempdir().unwrap();
        let theirs = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 29450)).unwrap();
        let (maps, _) = Maps::load(home.path(), 29450, 10);
        let serve = quiet();
        assert_eq!(maps.ensure("111111111", 8000, Some(29450), &[29451], &[], &serve), Some(29452));
        assert_eq!(saved(home.path()), vec![wanting("111111111", 8000, 29452, 29450)]);
        // Asked again while the number is still taken: it stays where it yielded to.
        assert_eq!(maps.ensure("111111111", 8000, Some(29450), &[29451], &[], &serve), Some(29452));
        drop(theirs);
    }

    #[tokio::test]
    async fn a_yielded_map_moves_back_when_its_number_is_free() {
        let home = tempfile::tempdir().unwrap();
        let theirs = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 29460)).unwrap();
        let (maps, _) = Maps::load(home.path(), 29460, 10);
        let serve = quiet();
        assert_eq!(maps.ensure("111111111", 8000, Some(29460), &[29461], &[], &serve), Some(29462));
        drop(theirs);
        assert_eq!(maps.ensure("111111111", 8000, Some(29460), &[29461], &[], &serve), Some(29460));
        assert_eq!(saved(home.path()), vec![wanting("111111111", 8000, 29460, 29460)]);
        assert_eq!(maps.target(29460).map(|m| m.port), Some(8000));
        assert_eq!(maps.target(29462), None);
        until("29462 stops answering", || !connects(29462)).await;
        assert!(connects(29460));
    }

    #[tokio::test]
    async fn a_map_on_its_own_number_is_not_moved() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29470, 10);
        let serve = quiet();
        assert_eq!(maps.ensure("111111111", 8000, Some(29470), &[], &[], &serve), Some(29470));
        assert_eq!(maps.ensure("333333333", 8000, Some(29470), &[], &[], &serve), Some(29471));
        assert_eq!(maps.ensure("111111111", 8000, Some(29470), &[], &[], &serve), Some(29470));
        assert_eq!(maps.list(), vec![wanting("111111111", 8000, 29470, 29470), wanting("333333333", 8000, 29471, 29470)]);
    }

    #[tokio::test]
    async fn two_maps_on_each_others_numbers_both_end_on_their_own() {
        let home = tempfile::tempdir().unwrap();
        write_json(&home.path().join(FILE), &vec![map("111111111", 8000, 29480), map("333333333", 5353, 29481)]).unwrap();
        let (maps, _) = Maps::load(home.path(), 29480, 10);
        let n = Arc::new(AtomicUsize::new(0));
        let serve = counting(n.clone());
        assert_eq!(maps.start(None, &serve), vec![]);
        assert_eq!(maps.ensure("111111111", 8000, Some(29481), &[], &[], &serve), Some(29481));
        // The listener A left is closed a moment later (its task is aborted, not yet dropped).
        maps.closed().await;
        assert_eq!(maps.ensure("333333333", 5353, Some(29480), &[], &[], &serve), Some(29480));
        assert_eq!(maps.target(29481).map(|m| m.id), Some("111111111".into()));
        assert_eq!(maps.target(29480).map(|m| m.id), Some("333333333".into()));
        assert_eq!(maps.list().len(), 2);
        // A took over C's listeners on 29481: they still accept.
        assert!(connects(29481) && connects(29480));
    }

    #[tokio::test]
    async fn a_map_of_an_old_sharer_avoids_seen_numbers() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29490, 10);
        assert_eq!(maps.ensure("111111111", 8000, None, &[29490, 29491], &[], &quiet()), Some(29492));
        assert_eq!(saved(home.path()), vec![map("111111111", 8000, 29492)]);
    }

    /// A wanted number that is this device's own share number (two sharers gave the same one)
    /// is not taken here even while nothing listens on it: this device's own share may be
    /// between listeners. The map yields at once, and one already on it moves off.
    #[tokio::test]
    async fn a_wanted_number_this_device_shares_on_is_never_taken() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29250, 10);
        let serve = quiet();
        assert!(free(29250));
        assert_eq!(maps.ensure("111111111", 8000, Some(29250), &[29250], &[29250], &serve), Some(29251));
        assert_eq!(saved(home.path()), vec![wanting("111111111", 8000, 29251, 29250)]);
        assert!(!connects(29250));
        // A map that sits on it already (from before this device shared on it) moves off.
        assert_eq!(maps.ensure("333333333", 8000, None, &[], &[], &serve), Some(29250));
        assert_eq!(maps.ensure("333333333", 8000, Some(29250), &[29250], &[29250], &serve), Some(29252));
        until("29250 is closed", || !connects(29250)).await;
    }

    /// A number outside this device's range is not one this device hands out, and 0 is no
    /// port at all: binding it would sit on a port the user's own server may want later. Such
    /// a map is placed as for a sharer from before numbers, and says it wanted nothing.
    #[tokio::test]
    async fn a_wanted_number_outside_the_range_is_ignored() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29580, 10);
        let serve = quiet();
        assert_eq!(maps.ensure("111111111", 8000, Some(5432), &[], &[], &serve), Some(29580));
        assert_eq!(maps.ensure("111111111", 8001, Some(0), &[], &[], &serve), Some(29581));
        assert_eq!(saved(home.path()), vec![map("111111111", 8000, 29580), map("111111111", 8001, 29581)]);
    }

    // The lease maps below: each a range of 2 in 29760-29773, lease ports 29780-29789 (29790-29797
    // are the map ranges of hub's paused tests).

    /// A lease map takes the sharer's own port number when it is free here, even outside the
    /// range and away from its share number, stays there, and is not written to the file.
    #[tokio::test]
    async fn a_lease_map_takes_the_same_number_and_is_not_saved() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29760, 2);
        let serve = quiet();
        maps.set_lease("111111111", 29780, true);
        assert!(maps.is_lease("111111111", 29780));
        assert_eq!(maps.ensure("111111111", 29780, Some(29761), &[], &[], &serve), Some(29780));
        assert!(connects(29780));
        assert!(!home.path().join(FILE).exists() || saved(home.path()).iter().all(|m| m.port != 29780));
        // Asked again while its share number is free: it does not move there.
        assert_eq!(maps.ensure("111111111", 29780, Some(29761), &[], &[], &serve), Some(29780));
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &serve), Some(29760));
        assert_eq!(saved(home.path()), vec![map("111111111", 8000, 29760)]);
        assert_eq!(maps.list(), vec![wanting("111111111", 29780, 29780, 29761), map("111111111", 8000, 29760)]);
    }

    #[tokio::test]
    async fn a_lease_map_falls_back_when_its_number_is_taken() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29762, 2);
        let theirs = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 29781)).unwrap();
        maps.set_lease("111111111", 29781, true);
        assert_eq!(maps.ensure("111111111", 29781, Some(29762), &[], &[], &quiet()), Some(29762));
        drop(theirs);
    }

    #[tokio::test]
    async fn a_lease_map_stays_where_it_was_placed() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29764, 2);
        let serve = quiet();
        let theirs = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 29782)).unwrap();
        maps.set_lease("111111111", 29782, true);
        assert_eq!(maps.ensure("111111111", 29782, Some(29764), &[], &[], &serve), Some(29764));
        drop(theirs);
        assert!(free(29782));
        assert_eq!(maps.ensure("111111111", 29782, Some(29764), &[], &[], &serve), Some(29764));
        assert!(!connects(29782));
    }

    /// Not a number this device shares on itself (`mine`), nor one another device's share has
    /// here (`avoid`): the lease map gets a number of the range.
    #[tokio::test]
    async fn a_lease_number_this_device_shares_is_not_taken() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29766, 2);
        let serve = quiet();
        assert!(free(29783));
        maps.set_lease("111111111", 29783, true);
        assert_eq!(maps.ensure("111111111", 29783, None, &[29783], &[29783], &serve), Some(29766));
        assert!(!connects(29783));
        maps.set_lease("111111111", 29784, true);
        assert_eq!(maps.ensure("111111111", 29784, None, &[29784], &[], &serve), Some(29767));
        assert!(!connects(29784));
    }

    #[tokio::test]
    async fn keep_drops_lease_marks() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29768, 2);
        maps.set_lease("111111111", 1, true);
        maps.set_lease("222222222", 1, true);
        maps.refresh("111111111", &[], &[29785], maps.listed());
        assert!(!maps.is_lease("111111111", 1) && maps.is_lease("111111111", 29785) && maps.is_lease("222222222", 1));
        assert_eq!(maps.ensure("111111111", 29785, None, &[], &[], &quiet()), Some(29785));
        maps.keep("111111111", &[]);
        assert!(!maps.is_lease("111111111", 29785));
        assert_eq!(maps.list(), vec![]);
        until("29785 is closed", || !connects(29785)).await;
        maps.keep_devices(&[]);
        assert!(!maps.is_lease("222222222", 1));
    }

    /// A lease map on a number of the range is not moved out of the way for a map whose number
    /// it is: the page open on it would break. That map yields.
    #[tokio::test]
    async fn a_lease_map_is_not_moved_for_another_maps_number() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29770, 2);
        let serve = quiet();
        maps.set_lease("111111111", 29770, true);
        assert_eq!(maps.ensure("111111111", 29770, Some(29771), &[], &[], &serve), Some(29770));
        assert_eq!(maps.ensure("333333333", 8000, Some(29770), &[], &[], &serve), Some(29771));
        assert_eq!(maps.target(29770).map(|m| m.id), Some("111111111".into()));
    }

    /// A refresh applies a list fetched before a tap placed its lease map: that map is not the
    /// list's to drop. One fetched after it is; a lease mark made before the list was fetched goes
    /// with the list, and the list's own leases are marked.
    #[tokio::test]
    async fn a_refresh_keeps_a_lease_placed_after_its_list_was_fetched() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29774, 2);
        let serve = quiet();
        maps.set_lease("111111111", 29776, true);
        assert_eq!(maps.ensure("111111111", 29776, None, &[], &[], &serve), Some(29776));
        let listed = maps.listed();
        maps.set_lease("111111111", 29777, true);
        assert_eq!(maps.ensure("111111111", 29777, None, &[], &[], &serve), Some(29777));
        maps.set_lease("222222222", 1, true);
        maps.refresh("111111111", &[8000], &[8000], listed);
        assert!(!maps.is_lease("111111111", 29776) && maps.is_lease("111111111", 29777), "only the later lease stays");
        assert!(maps.is_lease("111111111", 8000) && maps.is_lease("222222222", 1));
        assert_eq!(maps.list(), vec![map("111111111", 29777, 29777)]);
        until("29776 is closed", || !connects(29776)).await;
        assert!(connects(29777));
        maps.refresh("111111111", &[], &[], maps.listed());
        assert!(!maps.is_lease("111111111", 29777) && !maps.is_lease("111111111", 8000));
        assert_eq!(maps.list(), vec![]);
        until("29777 is closed", || !connects(29777)).await;
        assert!(maps.is_lease("222222222", 1));
    }

    /// A map left on a lease's own number after its mark went (the sharer shared the port as an
    /// ordinary one) is outside the range: it is not written to the file.
    #[tokio::test]
    async fn a_map_outside_the_range_is_not_saved() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29798, 2);
        let serve = quiet();
        maps.set_lease("111111111", 29789, true);
        assert_eq!(maps.ensure("111111111", 29789, None, &[], &[], &serve), Some(29789));
        maps.set_lease("111111111", 29789, false);
        assert_eq!(maps.ensure("222222222", 8000, None, &[], &[], &serve), Some(29798));
        assert!(maps.list().iter().any(|m| m.local == 29789), "the map itself stays");
        assert_eq!(saved(home.path()), vec![map("222222222", 8000, 29798)]);
    }

    #[tokio::test]
    async fn forget_drops_one_map_and_its_mark() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = Maps::load(home.path(), 29778, 2);
        let serve = quiet();
        maps.set_lease("111111111", 29788, true);
        assert_eq!(maps.ensure("111111111", 29788, None, &[], &[], &serve), Some(29788));
        assert_eq!(maps.ensure("111111111", 8000, None, &[], &[], &serve), Some(29778));
        maps.forget("111111111", 29788);
        assert!(!maps.is_lease("111111111", 29788));
        assert_eq!(maps.list(), vec![map("111111111", 8000, 29778)]);
        until("29788 is closed", || !connects(29788)).await;
    }

    #[test]
    fn windows_reserved_port_error_is_reported_as_reserved() {
        let reserved = std::io::Error::from_raw_os_error(WSAEACCES);
        assert!(is_reserved_port_error(&reserved));
        assert_eq!(bind_error_reason(&reserved), "端口被系统保留");

        let in_use = std::io::Error::new(ErrorKind::AddrInUse, "in use");
        assert!(!is_reserved_port_error(&in_use));
        assert_eq!(bind_error_reason(&in_use), "端口已被占用");
    }
}
