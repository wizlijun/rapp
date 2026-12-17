//! `rapp who scan` (spec §7.3): the TCP ports this device listens on that neither the directory nor rApp itself has, each
//! with its process and, where it can be told, the rApp terminal or the app it runs in. `lsof` lists them on macOS and
//! Linux (Linux without it: `/proc`); elsewhere there is nothing to list (the owner's call of 2026-12-14 for Windows).

use super::procs::{self, Proc};
use super::{all_or_cached, dest, my_services, off_thread};
use crate::state::State;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout_at, Instant};

/// How long listing the ports (`lsof`, `ps`, `ports.json`) has.
const LIST_WAIT: Duration = Duration::from_secs(10);
/// How long rapp-term has, for all the ports together, to say which terminal each process is in.
const TERMS_WAIT: Duration = Duration::from_secs(5);
/// Where `lsof` is: not looked up on `PATH`, which a service started by launchd or systemd may not have.
const LSOF: [&str; 3] = ["/usr/sbin/lsof", "/usr/bin/lsof", "/bin/lsof"];

/// A process listening on a TCP port, as `lsof` or `/proc` lists it: `comm` is its short name there.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Listening {
    pub port: u16,
    pub pid: u32,
    pub comm: String,
}

/// A port to list: its process, and the rApp terminal (by name) or the app it runs in, when that can be told.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Found {
    pub port: u16,
    pub pid: u32,
    pub comm: String,
    pub term: Option<String>,
    pub app: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ScanOut {
    /// False: this device cannot list its ports (another platform, or neither `lsof` nor `/proc` worked).
    pub supported: bool,
    /// By port.
    pub ports: Vec<Found>,
}

/// Which rApp terminal a process runs in: given in, so the tests have their own.
pub(crate) trait Terms: Send + Sync {
    /// The name of the terminal `pid` runs in; None when it runs in none, or it cannot be told.
    fn whose(&self, pid: u32) -> impl Future<Output = Option<String>> + Send;
}

/// rapp-term's `whose` (the nearest terminal above the process); nothing while terminal sessions are off, so no worker
/// is started for it.
struct StateTerms(Arc<State>);

impl Terms for StateTerms {
    async fn whose(&self, pid: u32) -> Option<String> {
        if !crate::term::usable(&self.0) {
            return None;
        }
        crate::term_cmd::whose(&self.0, pid).await.ok().flatten().map(|(_, name)| name).filter(|n| !n.is_empty())
    }
}

/// `lsof -F pcn`: a `p<pid>` line, its `c<command>`, then an `f<fd>` and `n<address>` per file. An `n` that is not
/// `<host>:<port>` (a connection, `a->b`) is skipped. A port listened on by IPv4 and IPv6 comes twice.
pub(crate) fn parse_lsof(out: &str) -> Vec<Listening> {
    let mut rows = Vec::new();
    let (mut pid, mut comm) = (None, String::new());
    for line in out.lines() {
        let mut chars = line.chars();
        let Some(tag) = chars.next() else { continue };
        let rest = chars.as_str();
        match tag {
            'p' => {
                pid = rest.parse::<u32>().ok();
                comm.clear();
            }
            'c' => comm = rest.to_string(),
            'n' => {
                if let (Some(pid), Some(port)) = (pid, port_of(rest)) {
                    rows.push(Listening { port, pid, comm: comm.clone() });
                }
            }
            _ => {}
        }
    }
    rows
}

/// The port of a listening address: `*:8765`, `127.0.0.1:8102`, `[::1]:8102`.
fn port_of(name: &str) -> Option<u16> {
    if name.contains("->") {
        return None;
    }
    name.rsplit_once(':')?.1.parse::<u16>().ok().filter(|p| *p != 0)
}

/// `/proc/net/tcp` or `tcp6`: (port, socket inode) of each row that is listening (state `0A`).
#[cfg(any(target_os = "linux", test))]
fn parse_proc_net(out: &str) -> Vec<(u16, u64)> {
    out.lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 10 || f[3] != "0A" {
                return None;
            }
            let port = u16::from_str_radix(f[1].rsplit_once(':')?.1, 16).ok()?;
            Some((port, f[9].parse().ok()?))
        })
        .collect()
}

/// The listening ports by `lsof`; None when it is not there or failed. Blocks.
fn by_lsof() -> Option<Vec<Listening>> {
    let lsof = LSOF.iter().find(|p| std::path::Path::new(p).exists())?;
    let out = Command::new(lsof)
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcn"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    // 1 is also what it says when nothing listens.
    matches!(out.status.code(), Some(0 | 1)).then(|| parse_lsof(&String::from_utf8_lossy(&out.stdout)))
}

/// Linux without `lsof`: the listening sockets in `/proc/net/tcp{,6}`, found in `/proc/<pid>/fd`. A socket of a process
/// that cannot be looked into (another user's) is left out. None when `/proc/net` cannot be read. Blocks.
#[cfg(target_os = "linux")]
fn by_proc() -> Option<Vec<Listening>> {
    let mut socks: HashMap<u64, u16> = HashMap::new();
    let mut read_any = false;
    for f in ["/proc/net/tcp", "/proc/net/tcp6"] {
        if let Ok(s) = std::fs::read_to_string(f) {
            read_any = true;
            socks.extend(parse_proc_net(&s).into_iter().map(|(port, inode)| (inode, port)));
        }
    }
    if !read_any {
        return None;
    }
    let mut rows = Vec::new();
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Ok(fds) = std::fs::read_dir(e.path().join("fd")) else { continue };
        let mut comm = None;
        for fd in fds.flatten() {
            let Ok(link) = std::fs::read_link(fd.path()) else { continue };
            let inode = link.to_str().and_then(|l| l.strip_prefix("socket:[")?.strip_suffix(']')?.parse::<u64>().ok());
            let Some(port) = inode.and_then(|i| socks.get(&i)) else { continue };
            let comm = comm.get_or_insert_with(|| std::fs::read_to_string(e.path().join("comm")).map(|s| s.trim().to_string()).unwrap_or_default());
            rows.push(Listening { port: *port, pid, comm: comm.clone() });
        }
    }
    Some(rows)
}

#[cfg(not(target_os = "linux"))]
fn by_proc() -> Option<Vec<Listening>> {
    None
}

/// Every listening TCP port of this device; None when they cannot be listed here. Blocks.
fn listening() -> Option<Vec<Listening>> {
    if !procs::SUPPORTED {
        return None;
    }
    by_lsof().or_else(by_proc)
}

/// The app a process is in, by its path: the outermost `<name>.app/` (a helper inside an app is that app's).
fn app_of(path: &str) -> Option<String> {
    let at = path.find(".app/")?;
    let name = path[..at].rsplit('/').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// The ports the directory has for this device's services (`ports`, and a `check` by port), and `ours`.
fn known_ports(all: &Value, device: &str, ours: &[u16]) -> HashSet<u16> {
    let mut known: HashSet<u16> = ours.iter().copied().collect();
    for (_, rec) in my_services(all, device) {
        let ports = rec.get("ports").and_then(Value::as_array).into_iter().flatten();
        let check = rec.get("check").map(|c| &c["port"]);
        known.extend(ports.chain(check).filter_map(Value::as_u64).filter_map(|p| u16::try_from(p).ok()));
    }
    known
}

/// The ports rApp itself listens on here: this service's (and its IPC port, `ipc` as `ports.json` has it), the center
/// service's, this device's own shares' numbers and the local ports of other devices' shares. A shared port itself is
/// the user's program's, and stays.
fn rapp_ports(state: &State, ipc: Option<(u16, u16)>) -> Vec<u16> {
    let mut ours = vec![state.port];
    ours.extend(ipc.map(|(_, ipc)| ipc));
    ours.extend(state.companions.ports());
    ours.extend(state.own.numbers());
    ours.extend(state.maps.list().into_iter().map(|m| m.local));
    ours
}

/// What `scan` lists of `listening` (None: nothing could be listed): a line a port, the lowest pid, without the ports in
/// `known` or listened on by this service's own process or a program it started (rApp's, whichever they are: the IPC
/// port, on Linux, is in no file; rapp-term and rapp-host listen on ports of their own). The name and app come from `procs` when it has the pid.
pub(crate) async fn scan_on<T: Terms>(listening: Option<Vec<Listening>>, procs: Option<&[Proc]>, known: &HashSet<u16>, terms: &T) -> ScanOut {
    let Some(mut listening) = listening else { return ScanOut::default() };
    let me = std::process::id();
    // The programs this service starts (rapp-term, rapp-host): rApp's. A program in a terminal is further down (the
    // terminal's shell's), and stays.
    let helpers: HashSet<u32> = procs.into_iter().flatten().filter(|p| p.ppid == me).map(|p| p.pid).collect();
    listening.retain(|l| !known.contains(&l.port) && l.pid != me && !helpers.contains(&l.pid));
    listening.sort_by_key(|l| (l.port, l.pid));
    listening.dedup_by_key(|l| l.port);
    let paths: HashMap<u32, &str> = procs.into_iter().flatten().map(|p| (p.pid, p.comm.as_str())).collect();
    let until = Instant::now() + TERMS_WAIT;
    let mut in_term: HashMap<u32, Option<String>> = HashMap::new();
    let mut ports = Vec::with_capacity(listening.len());
    for l in listening {
        let term = match in_term.get(&l.pid) {
            Some(t) => t.clone(),
            None => {
                let t = timeout_at(until, terms.whose(l.pid)).await.ok().flatten();
                in_term.insert(l.pid, t.clone());
                t
            }
        };
        let path = paths.get(&l.pid).copied();
        let comm = path.and_then(|p| p.rsplit('/').next()).filter(|c| !c.is_empty()).map_or(l.comm, str::to_string);
        ports.push(Found { port: l.port, pid: l.pid, comm, term, app: path.and_then(app_of) });
    }
    ScanOut { supported: true, ports }
}

#[cfg(target_os = "macos")]
fn saved_ports(home: &std::path::Path) -> Option<(u16, u16)> {
    crate::ports::read(home)
}

#[cfg(not(target_os = "macos"))]
fn saved_ports(_home: &std::path::Path) -> Option<(u16, u16)> {
    None
}

/// This device's ports that neither the directory (the center service's, else the CLI's copy) nor rApp has.
pub(crate) async fn scan(state: &Arc<State>) -> Result<ScanOut, String> {
    let home = state.home.clone();
    let listed = off_thread(LIST_WAIT, move || (listening(), procs::list(), saved_ports(&home))).await;
    let Some((listening, procs, ipc)) = listed else { return Err("列端口太慢，没列出来".into()) };
    if listening.is_none() {
        return Ok(ScanOut::default());
    }
    let ours = rapp_ports(state, ipc);
    let known = match crate::sink::own_id(state) {
        Some(device) => known_ports(&all_or_cached(dest(state).as_ref(), &state.home).await, &device, &ours),
        None => ours.into_iter().collect(),
    };
    Ok(scan_on(listening, procs.as_deref(), &known, &StateTerms(state.clone())).await)
}

pub(crate) fn out_json(out: &ScanOut) -> Value {
    let ports: Vec<Value> =
        out.ports.iter().map(|f| json!({"port": f.port, "pid": f.pid, "comm": f.comm, "term": f.term, "app": f.app})).collect();
    json!({"ok": true, "supported": out.supported, "ports": ports})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term_cmd::tests::{dev, CHILD};
    use rapp_who::svc_id;

    const D: &str = "250068177";

    fn at(port: u16, pid: u32, comm: &str) -> Listening {
        Listening { port, pid, comm: comm.into() }
    }

    /// No process is in a terminal.
    struct NoTerms;

    impl Terms for NoTerms {
        async fn whose(&self, _pid: u32) -> Option<String> {
            None
        }
    }

    #[test]
    fn parse_lsof_output() {
        // `lsof -nP -iTCP -sTCP:LISTEN -F pcn`: a process, then its files; IPv4 and IPv6 of one port, a name with a space.
        let out = "p501\ncrapp-cent\nf7\nn127.0.0.1:8102\nf8\nn[::1]:8102\np4242\ncPython\nf3\nn*:8765\n\
                   p77\ncCode Helper\nf40\nn[::]:5173\nf41\nn127.0.0.1:5173->127.0.0.1:60000\nf42\nnlocalhost:x\n";
        assert_eq!(
            parse_lsof(out),
            vec![at(8102, 501, "rapp-cent"), at(8102, 501, "rapp-cent"), at(8765, 4242, "Python"), at(5173, 77, "Code Helper")]
        );
        assert_eq!(parse_lsof(""), Vec::new());
    }

    #[test]
    fn proc_net_tcp_lists_listening_sockets() {
        let tcp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 31337 1 0000000000000000 100 0 0 10 0\n\
   1: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 31338 1 0000000000000000 20 4 30 10 -1\n";
        let tcp6 = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 00000000000000000000000000000000:213D 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1 0000000000000000 100 0 0 10 0\n";
        assert_eq!(parse_proc_net(tcp), vec![(8080, 31337)]);
        assert_eq!(parse_proc_net(tcp6), vec![(8509, 4242)]);
    }

    #[test]
    fn app_is_the_outermost_bundle() {
        assert_eq!(app_of("/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper").as_deref(), Some("Visual Studio Code"));
        assert_eq!(app_of("/usr/bin/python3"), None);
        assert_eq!(app_of("python3"), None);
    }

    #[tokio::test]
    async fn scan_drops_known_and_rapp_ports() {
        let all = json!({"entries": {
            svc_id(D, "asr"): {"v": 1, "rec": {"name": "asr", "ports": [8790, 8791], "check": {"port": 9000}}},
            svc_id("111111111", "web"): {"v": 1, "rec": {"name": "web", "ports": [5173]}},
        }});
        let known = known_ports(&all, D, &[8102, 47001]);
        let listening = vec![
            at(8790, 10, "python3"),
            at(8791, 10, "python3"),
            at(9000, 11, "node"),
            at(8102, 12, "rapp-center"),
            at(47001, 13, "rapp-service"),
            at(8765, 14, "Python"),
            at(8765, 14, "Python"),
            at(5173, 15, "node"),
            at(3000, 16, "ruby"),
            at(3000, 17, "ruby"),
        ];
        let out = scan_on(Some(listening), None, &known, &NoTerms).await;
        assert!(out.supported);
        let rows: Vec<(u16, u32, &str)> = out.ports.iter().map(|f| (f.port, f.pid, f.comm.as_str())).collect();
        // Another device's service is not this one's: 5173 is listed. One line a port, the lowest pid.
        assert_eq!(rows, vec![(3000, 16, "ruby"), (5173, 15, "node"), (8765, 14, "Python")]);
        // Nothing could be listed.
        let none = scan_on(None, None, &known, &NoTerms).await;
        assert_eq!((none.supported, none.ports.len()), (false, 0));
        assert_eq!(out_json(&none), json!({"ok": true, "supported": false, "ports": []}));
    }

    #[tokio::test]
    async fn rapp_own_ports_are_known() {
        let d = dev(|_| None).await;
        let s = &d.svc.state;
        let ours = rapp_ports(s, saved_ports(&s.home));
        assert!(ours.contains(&s.port), "{ours:?}");
        if let Some((_, ipc)) = saved_ports(&s.home) {
            assert!(ours.contains(&ipc), "{ours:?}");
        }
        // A port this service process listens on is rApp's, whatever it is.
        let me = std::process::id();
        let out = scan_on(Some(vec![at(40001, me, "rapp-service"), at(40002, me + 1, "node")]), None, &HashSet::new(), &NoTerms).await;
        assert_eq!(out.ports.iter().map(|f| f.port).collect::<Vec<_>>(), vec![40002]);
    }

    #[tokio::test]
    async fn rapp_helpers_are_dropped_but_programs_in_terminals_stay() {
        let me = std::process::id();
        // rapp-term and rapp-host are this service's children; a shell in a terminal is rapp-term's, its program the shell's.
        let procs = vec![
            Proc { pid: 900, ppid: me, comm: "/Applications/rapp.app/Contents/MacOS/rapp-term".into() },
            Proc { pid: 903, ppid: me, comm: "/Applications/rapp.app/Contents/MacOS/rapp-host".into() },
            Proc { pid: 901, ppid: 900, comm: "/bin/zsh".into() },
            Proc { pid: 902, ppid: 901, comm: "/usr/bin/python3".into() },
            Proc { pid: 904, ppid: 900, comm: "/usr/local/bin/node".into() },
        ];
        let listening = vec![at(57184, 900, "rapp-term"), at(55507, 903, "rapp-host"), at(8765, 902, "Python"), at(3000, 904, "node")];
        let out = scan_on(Some(listening), Some(&procs), &HashSet::new(), &NoTerms).await;
        assert_eq!(out.ports.iter().map(|f| (f.port, f.comm.as_str())).collect::<Vec<_>>(), vec![(3000, "node"), (8765, "python3")]);
    }

    #[tokio::test]
    async fn pid_maps_to_term() {
        let d = dev(|req| {
            Some(match req["op"].as_str() {
                Some("whose") if req["pid"] == 42 => json!({"ok": true, "term": CHILD, "name": "kid"}),
                Some("whose") if req["pid"] == 9 => json!({"error": "text terminal busy"}),
                _ => json!({"error": "not found"}),
            })
        })
        .await;
        let terms = StateTerms(d.svc.state.clone());
        let procs = vec![
            Proc { pid: 42, ppid: 1, comm: "/usr/local/bin/python3".into() },
            Proc { pid: 7, ppid: 1, comm: "/Applications/Visual Studio Code.app/Contents/MacOS/Electron".into() },
        ];
        let listening = vec![at(8765, 42, "Python"), at(5173, 7, "Electron"), at(6000, 9, "x"), at(6001, 8, "y")];
        let out = scan_on(Some(listening), Some(&procs), &HashSet::new(), &terms).await;
        let rows: Vec<(u16, &str, Option<&str>, Option<&str>)> =
            out.ports.iter().map(|f| (f.port, f.comm.as_str(), f.term.as_deref(), f.app.as_deref())).collect();
        assert_eq!(
            rows,
            vec![
                (5173, "Electron", None, Some("Visual Studio Code")),
                (6000, "x", None, None),
                (6001, "y", None, None),
                // The name from the process table, which has the whole path.
                (8765, "python3", Some("kid"), None),
            ]
        );
        assert_eq!(
            out_json(&out)["ports"][3],
            json!({"port": 8765, "pid": 42, "comm": "python3", "term": "kid", "app": null})
        );
    }
}
