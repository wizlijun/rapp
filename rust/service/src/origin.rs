//! Where a request at the local IPC comes from (external-risk card spec §4): the process at the other end, and the rApp
//! terminal it runs in, told by that process and never by what the request says (`RAPP_TERM`). From a terminal marked
//! 外部风险 next to nothing is done (§5): [`gate`].
//!
//! The marks are serve's `risk.json` in the terminal directory, which serve writes whole on every change (a card that
//! a person allowed included): read as it is now for each request, and only while there is one at all is the process looked
//! up, once a connection. What cannot be told (the process is gone, serve does not answer) is taken for no terminal (§4.2).

use crate::state::State;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;

pub use rapp_term::serve::risk::{RISK_CARD, RISK_CARD_MSG};

/// The answer to what a card marked 外部风险 may not do.
pub fn refused() -> Value {
    json!({"ok": false, "error": RISK_CARD, "msg": RISK_CARD_MSG})
}

/// The terminals marked 外部风险, as serve's `risk.json` has them now: none when it is not there; None when it cannot be
/// read, which is taken for some.
pub fn marks(state: &State) -> Option<BTreeSet<String>> {
    match std::fs::read(state.home.join("term").join("risk.json")) {
        Ok(b) => serde_json::from_slice(&b).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(BTreeSet::new()),
        Err(_) => None,
    }
}

/// How the program at the other end of an IPC connection is reached.
#[derive(Clone, Copy, Debug)]
pub enum Peer {
    /// The socket: the process the system says, if it does.
    Sock(Option<u32>),
    /// TCP on 127.0.0.1: the other end's port, and the IPC's own.
    Tcp { peer: u16, ipc: u16 },
}

/// The process and the terminal of one IPC connection, each looked up once, when first wanted (§4.2): they do not change.
pub struct Origin {
    peer: Peer,
    pid: Option<Option<u32>>,
    /// The terminal (id, name) and whether serve said it was marked then.
    term: Option<Option<(String, String, bool)>>,
}

impl Origin {
    pub fn new(peer: Peer) -> Origin {
        Origin { peer, pid: None, term: None }
    }

    /// The process at the other end; none when the system does not say.
    pub async fn pid(&mut self) -> Option<u32> {
        if let Some(p) = self.pid {
            return p;
        }
        let p = match self.peer {
            Peer::Sock(p) => p,
            Peer::Tcp { peer, ipc } => tokio::task::spawn_blocking(move || tcp_pid(peer, ipc)).await.ok().flatten(),
        };
        self.pid = Some(p);
        p
    }

    /// The terminal of this device the process runs in, by its id and name; none when it runs in none, or that cannot be
    /// told now (asked again next time then).
    pub async fn term(&mut self, state: &Arc<State>) -> Option<(String, String)> {
        self.found(state).await.map(|(id, name, _)| (id, name))
    }

    async fn found(&mut self, state: &Arc<State>) -> Option<(String, String, bool)> {
        if let Some(t) = &self.term {
            return t.clone();
        }
        let pid = self.pid().await?;
        let t = whose(state, pid).await.ok()?;
        self.term = Some(t.clone());
        t
    }

    /// The card marked 外部风险 (id, name) the request comes from, as the marks are now; none with no mark at all, and then
    /// nothing is looked up.
    pub async fn risk(&mut self, state: &Arc<State>) -> Option<(String, String)> {
        let marks = marks(state);
        if marks.as_ref().is_some_and(BTreeSet::is_empty) {
            return None;
        }
        let (id, name, said) = self.found(state).await?;
        // Unreadable: as serve said when it was asked.
        let marked = marks.map_or(said, |m| m.contains(&id));
        marked.then_some((id, name))
    }
}

/// The terminal of this device that process `pid` runs in (rapp-term's `whose`): its id, its name and whether it is marked
/// 外部风险; none when it runs in none. `Err`: serve cannot say now.
async fn whose(state: &Arc<State>, pid: u32) -> Result<Option<(String, String, bool)>, ()> {
    if !crate::term::usable(state) {
        return Ok(None);
    }
    let v = crate::term::ask(state, &json!({"op": "whose", "pid": pid})).await.map_err(|_| ())?;
    if v["ok"] != true {
        return if v["error"] == "not found" { Ok(None) } else { Err(()) };
    }
    let Some(term) = crate::term_cmd::term_id(&v["term"]) else { return Ok(None) };
    Ok(Some((term.into(), v["name"].as_str().unwrap_or_default().into(), v["risk"] == true)))
}

/// What a card marked 外部风险 may ask (§5): a line to a Host (`rapp host send`, here or `--on` another device), and a look at
/// this device's queue of such lines, which it is shown only its own of. Nothing else, nor anything else for another device.
/// Never as the Claude app (`rapp mcp`, rapp-mcp spec §6): a bot there would pass for it.
fn allowed(cmd: &Value) -> bool {
    let here = cmd["device"].is_null() || cmd["device"] == "";
    cmd["cmd"] == "host_send" && (cmd["look"] != true || here) && cmd["from"].is_null()
}

/// Whether the IPC command `cmd` from `origin` may go on (§5): Ok with the card marked 外部风险 it comes from, if any; Err with
/// the answer when that card may not do it.
pub async fn gate(state: &Arc<State>, origin: &mut Origin, cmd: &Value) -> Result<Option<(String, String)>, Value> {
    let Some(card) = origin.risk(state).await else { return Ok(None) };
    if allowed(cmd) {
        return Ok(Some(card));
    }
    // A name of the IPC's own, never what else the program may have sent.
    let what = cmd["cmd"].as_str().filter(|c| c.len() <= 32 && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')).unwrap_or("other");
    state.log.event(Lvl::Info, "risk_card_refused", json!({"cmd": what}));
    Err(refused())
}

/// The `rapp term` command `cmd` as it is asked, and the process it is asked for (external-risk card spec §4.3). An answer to
/// a card or a question (`--allow-once`, `--deny`, a card's keys, the keys of approve-tier spec §3.6) is the terminal's the process runs in, whatever it says:
/// never a person's when it runs in one. Taking a mark off goes with that process however it was reached (TCP too). Any other
/// as it was.
pub async fn by_process(state: &Arc<State>, origin: &mut Origin, cmd: &Value, peer_pid: Option<u32>) -> (Value, Option<u32>) {
    let keys: Vec<String> = serde_json::from_value(cmd["keys"].clone()).unwrap_or_default();
    let answers = cmd["cmd"] == "term_send"
        && (cmd["allow_once"] == true || cmd["deny"] == true || rapp_term::serve::gate::is_card_key(&keys) || rapp_term::serve::approve::is_tier_key(&keys));
    if !answers && cmd["cmd"] != "term_risk" {
        return (cmd.clone(), peer_pid);
    }
    let pid = origin.pid().await.or(peer_pid);
    let mut cmd = cmd.clone();
    if answers {
        if let Some((term, _)) = origin.term(state).await {
            cmd["caller"] = json!(term);
        }
    }
    (cmd, pid)
}

/// The process with the TCP connection from `peer` to `ipc` on this machine: the one that holds the socket whose own port is
/// `peer` and whose other end's is `ipc`. None when none is found, or the system does not say.
#[cfg(target_os = "macos")]
fn tcp_pid(peer: u16, ipc: u16) -> Option<u32> {
    let me = std::process::id() as i32;
    all_pids()?.into_iter().filter(|p| *p > 0 && *p != me).find(|p| holds(*p, peer, ipc)).map(|p| p as u32)
}

/// Every process there is.
#[cfg(target_os = "macos")]
fn all_pids() -> Option<Vec<i32>> {
    let mut room = 2048;
    loop {
        let mut pids = vec![0i32; room];
        // SAFETY: `pids` has room for that many bytes. The answer is how many it wrote.
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), (room * std::mem::size_of::<i32>()) as i32) };
        if n <= 0 {
            return None;
        }
        let n = n as usize;
        // A full list may be cut short.
        if n < room {
            pids.truncate(n);
            return Some(pids);
        }
        room *= 2;
    }
}

/// Whether process `pid` has a TCP socket whose own port is `local` and whose other end's is `remote`.
#[cfg(target_os = "macos")]
fn holds(pid: i32, local: u16, remote: u16) -> bool {
    // `struct socket_fdinfo` of <sys/proc_info.h>, which the libc crate does not have: its size, where `soi_kind` is, and in
    // the `in_sockinfo` of a TCP socket `insi_fport` and `insi_lport` (ints holding the port as the network has it).
    const SIZE: usize = 792;
    const KIND: usize = 256;
    const FPORT: usize = 264;
    const LPORT: usize = 268;
    const PROC_PIDFDSOCKETINFO: i32 = 3;
    const SOCKINFO_TCP: i32 = 2;
    let one = std::mem::size_of::<libc::proc_fdinfo>();
    let mut room = 64;
    let fds = loop {
        let mut fds: Vec<libc::proc_fdinfo> = Vec::with_capacity(room);
        // SAFETY: `fds` has room for that many bytes.
        let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), (room * one) as i32) };
        if n <= 0 {
            return false;
        }
        let n = n as usize / one;
        // SAFETY: the kernel wrote `n` of them.
        unsafe { fds.set_len(n) };
        if n < room {
            break fds;
        }
        room *= 2;
    };
    let int = |info: &[u8], at: usize| i32::from_ne_bytes([info[at], info[at + 1], info[at + 2], info[at + 3]]);
    let port = |info: &[u8], at: usize| u16::from_be(int(info, at) as u16);
    fds.iter().filter(|f| f.proc_fdtype == libc::PROX_FDTYPE_SOCKET as u32).any(|fd| {
        let mut info = [0u8; SIZE];
        // SAFETY: `info` is as long as said.
        let n = unsafe { libc::proc_pidfdinfo(pid, fd.proc_fd, PROC_PIDFDSOCKETINFO, info.as_mut_ptr().cast(), SIZE as i32) };
        n as usize == SIZE && int(&info, KIND) == SOCKINFO_TCP && port(&info, LPORT) == local && port(&info, FPORT) == remote
    })
}

#[cfg(target_os = "linux")]
fn tcp_pid(peer: u16, ipc: u16) -> Option<u32> {
    let inode = ["/proc/net/tcp", "/proc/net/tcp6"].iter().find_map(|f| inode_of(&std::fs::read_to_string(f).ok()?, peer, ipc))?;
    let want = format!("socket:[{inode}]");
    let me = std::process::id();
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()).filter(|p| *p != me) else { continue };
        let Ok(fds) = std::fs::read_dir(e.path().join("fd")) else { continue };
        if fds.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|l| l.as_os_str() == want.as_str())) {
            return Some(pid);
        }
    }
    None
}

/// The inode of the socket in `table` (`/proc/net/tcp` or `tcp6`) whose own port is `local` and whose other end's is `remote`.
#[cfg(any(target_os = "linux", test))]
fn inode_of(table: &str, local: u16, remote: u16) -> Option<u64> {
    let port = |a: &str| u16::from_str_radix(a.rsplit(':').next()?, 16).ok();
    table.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let (from, to, inode) = (f.get(1)?, f.get(2)?, f.get(9)?);
        (port(from)? == local && port(to)? == remote).then(|| inode.parse().ok()).flatten()
    })
}

/// Elsewhere (Windows) not looked up in this part (§8).
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn tcp_pid(_peer: u16, _ipc: u16) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection this process makes to itself on 127.0.0.1: the process found for its client end is this one. (The
    /// lookup leaves out the service's own process, so it is asked here of a child that holds the client end.)
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_tcp_connection_tells_its_process() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let ipc = l.local_addr().unwrap().port();
        // A child process holds the client end: `nc` when installed (macOS), else `python3` (Arch/Omarchy).
        let mut cmd = if std::path::Path::new("/usr/bin/nc").exists() {
            let mut c = std::process::Command::new("/usr/bin/nc");
            c.args(["127.0.0.1", &ipc.to_string()]);
            c
        } else {
            let mut c = std::process::Command::new("/usr/bin/python3");
            c.args(["-c", "import socket, sys; s = socket.create_connection(('127.0.0.1', int(sys.argv[1]))); sys.stdin.read()", &ipc.to_string()]);
            c
        };
        let mut child = cmd
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let (_s, from) = l.accept().unwrap();
        let found = tcp_pid(from.port(), ipc);
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(found, Some(child.id()));
        // No such connection.
        assert_eq!(tcp_pid(from.port(), ipc.wrapping_add(1)), None);
    }

    /// This process's own sockets are left out: the service holds the other end of every IPC connection.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn its_own_end_is_not_taken() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let ipc = l.local_addr().unwrap().port();
        let c = std::net::TcpStream::connect(("127.0.0.1", ipc)).unwrap();
        let _accepted = l.accept().unwrap();
        assert_eq!(tcp_pid(c.local_addr().unwrap().port(), ipc), None);
    }

    #[test]
    fn the_inode_of_a_connection_in_the_table() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
                        0: 0100007F:5615 00000000:0000 0A 00000000:00000000 00:00000000 00000000   501        0 1111 1 0
                        1: 0100007F:C350 0100007F:5615 01 00000000:00000000 00:00000000 00000000   501        0 2222 1 0
                        2: 0100007F:5615 0100007F:C350 01 00000000:00000000 00:00000000 00000000   501        0 3333 1 0
";
        // 0x5615 is 22037, 0xC350 is 50000: the client's end is the one from 50000 to 22037.
        assert_eq!(inode_of(table, 50000, 22037), Some(2222));
        assert_eq!(inode_of(table, 22037, 50000), Some(3333));
        assert_eq!(inode_of(table, 50001, 22037), None);
        assert_eq!(inode_of("", 1, 2), None);
    }

    #[test]
    fn a_card_may_only_send_a_line_to_a_host() {
        assert!(allowed(&json!({"cmd": "host_send", "text": "x"})));
        assert!(allowed(&json!({"cmd": "host_send", "device": "mini", "text": "x"})));
        assert!(allowed(&json!({"cmd": "host_send", "look": true})));
        assert!(allowed(&json!({"cmd": "host_send", "look": true, "device": ""})));
        // Another device's queue has others' lines.
        assert!(!allowed(&json!({"cmd": "host_send", "look": true, "device": "mini"})));
        // `rapp mcp` in a card (rapp-mcp spec §6): refused, here or for another device, whatever it says it is.
        for cmd in [json!({"cmd": "host_send", "text": "x", "from": "mcp"}), json!({"cmd": "host_send", "device": "mini", "text": "x", "from": "mcp"}), json!({"cmd": "host_send", "text": "x", "from": "cli"})] {
            assert!(!allowed(&cmd), "{cmd}");
        }
        for cmd in ["term_ls", "term_send", "term_risk", "res_ls", "res_get", "app_ls", "gather_add", "host_set", "emit", "status", "risk_check", "view", "view_done", "voice_start", "voice_stop", "voice_cancel", "voice_serve", "tv_ls", "tv_show", "tv_meeting", "tv_add", "tv_rm", "tv_now", "res_add", ""] {
            assert!(!allowed(&json!({"cmd": cmd})), "{cmd}");
        }
    }
}
