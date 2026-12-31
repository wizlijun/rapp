//! Local ports for other devices' shares in the service: the table and its rules are
//! `rapp_ports`; a connection goes on through `pipe::open`, by the same road as `rapp pipe`
//! (LAN, direct or relay). The service listens for the whole system on a PC.

use crate::state::State;
use rapp_net::log::{Log, Lvl};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

pub use rapp_ports::{free, listen, Leased, Maps, COUNT, FIRST};

impl rapp_ports::Carrier for State {
    fn maps(&self) -> &Maps {
        &self.maps
    }

    fn log(&self) -> &Log {
        &self.log
    }

    async fn open(&self, id: &str, port: u16) -> Result<rapp_conn::Pipe, String> {
        crate::pipe::open(self, id, port).await.map(|(pipe, _)| pipe).map_err(|e| e.as_str().to_string())
    }

    async fn open_reply(&self, id: &str, port: u16) -> Result<(rapp_conn::Pipe, serde_json::Value), String> {
        crate::pipe::open_reply(self, id, port).await.map(|(pipe, reply, _)| (pipe, reply)).map_err(|e| e.as_str().to_string())
    }

    async fn open_udp(&self, id: &str, port: u16) -> Result<rapp_conn::Pipe, String> {
        let (pipe, reply) = crate::pipe::stream(self, id, &rapp_net::msg::Op::KvmUdp { port }).await.map_err(|e| e.as_str().to_string())?;
        if reply["ok"] != true {
            return Err(reply["error"].as_str().unwrap_or("bad reply").to_string());
        }
        Ok(pipe)
    }

    fn traffic(&self) {
        self.activity.touch();
    }
}

/// `rapp_ports::ensure_all` for the shares `(port, wanted)` of the device `id`, in the running
/// service: away from the numbers seen on other devices and this device's own.
pub async fn ensure_all(state: &Arc<State>, id: &str, wants: &[(u16, Option<u16>)]) -> Vec<Option<u16>> {
    let (avoid, mine) = numbers(state);
    let before = state.maps.snapshot();
    let got = rapp_ports::ensure_all(&state.maps, id, wants, &avoid, &mine, &serve(state)).await;
    log_moves(state, &before, "ensure").await;
    got
}

/// `rapp_ports::place_lease` for a port of the device `id` that `pipe::lease` got, away from the
/// same numbers as `ensure_all`: its local port here, None when none could be had.
pub async fn place_lease(state: &Arc<State>, id: &str, leased: &Leased) -> Option<u16> {
    let (avoid, mine) = numbers(state);
    let before = state.maps.snapshot();
    let got = rapp_ports::place_lease(&state.maps, id, leased, &avoid, &mine, &serve(state)).await;
    log_moves(state, &before, "lease").await;
    got
}

/// Logs what a placement round changed since `before` (`rapp_ports::moved`, owner feedback 2026-12-31 problem 2): a
/// map off its number and what holds that number (on macOS, in the full build, also the program listening there, by pid and name; the edge build has no runner to ask `lsof`), one
/// back on it, a map for a lease made or gone. `at` is the step (`ensure`, `lease`, `refresh`, `unlease`).
pub async fn log_moves(state: &State, before: &[rapp_ports::Was], at: &str) {
    let (_, mine) = numbers(state);
    for (ev, v) in rapp_ports::moved(before, &state.maps, &mine, at) {
        #[cfg(all(target_os = "macos", feature = "full"))]
        let v = with_listener(state, v).await;
        let lvl = if ev == "map_yielded" { Lvl::Warn } else { Lvl::Info };
        state.log.event(lvl, ev, v);
    }
}

/// macOS: a `map_yielded` whose number a program has, with that program's pid and name when `lsof` finds it.
#[cfg(all(target_os = "macos", feature = "full"))]
async fn with_listener(state: &State, mut v: serde_json::Value) -> serde_json::Value {
    if v["by"] == "program" {
        let port = v["wanted"].as_u64().and_then(|n| u16::try_from(n).ok()).unwrap_or(0);
        if let Some((pid, comm)) = listener_of(state, port).await {
            v["pid"] = serde_json::json!(pid);
            v["comm"] = serde_json::json!(comm);
        }
    }
    v
}

/// macOS: the process of this user that listens on TCP `port` (`lsof` sees no other account's), by pid and name.
#[cfg(all(target_os = "macos", feature = "full"))]
async fn listener_of(state: &State, port: u16) -> Option<(u32, String)> {
    if port == 0 {
        return None;
    }
    let args: Vec<String> = vec!["-nP".into(), format!("-iTCP:{port}"), "-sTCP:LISTEN".into(), "-Fpc".into()];
    let runner = state.runner.clone();
    let out = tokio::time::timeout(LSOF_WAIT, tokio::task::spawn_blocking(move || runner.run("/usr/sbin/lsof", &args))).await;
    lsof_listener(&out.ok()?.ok()?.ok()?.stdout)
}

/// How long `lsof` gets to say who listens on a port.
#[cfg(all(target_os = "macos", feature = "full"))]
const LSOF_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The first process in `lsof -Fpc` output: its `p` (pid) line and the `c` (command name) line after it.
#[cfg_attr(not(all(target_os = "macos", feature = "full")), allow(dead_code))]
fn lsof_listener(out: &str) -> Option<(u32, String)> {
    let mut lines = out.lines();
    let pid = lines.find_map(|l| l.strip_prefix('p')?.parse::<u32>().ok())?;
    let comm = lines.find_map(|l| l.strip_prefix('c')).unwrap_or("").to_string();
    Some((pid, comm))
}


/// The numbers a map keeps away from (those seen on other devices, and this device's own), and
/// this device's own.
fn numbers(state: &State) -> (Vec<u16>, Vec<u16>) {
    let mine: Vec<u16> = state.shares.list().iter().filter_map(|s| s.local).collect();
    let mut avoid = state.numbers.seen();
    avoid.extend(&mine);
    (avoid, mine)
}

/// The accept loop of a map's listener in the running service.
pub fn serve(state: &Arc<State>) -> impl Fn(TcpListener, u16) -> JoinHandle<()> {
    // Accept errors are waited out: a PC does not take a listener away.
    rapp_ports::serve(state.clone(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsof_listener_reads_the_first_process() {
        assert_eq!(lsof_listener("p812\ncnode\nf23\np900\ncvite\n"), Some((812, "node".into())));
        assert_eq!(lsof_listener("p812\n"), Some((812, String::new())));
        assert_eq!(lsof_listener(""), None);
        assert_eq!(lsof_listener("lsof: WARNING\n"), None);
    }
}
