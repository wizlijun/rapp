//! macOS: the service's two ports move together when they are taken (multi-account design §3.2).
//!
//! Group k is UDP `P+2k` and TCP `I+2k`, k = 0…15, from `service.json`'s `port` / `ipc_port`
//! (22028 / 22029 unless set); a port set to 0 stays 0 (the system picks it). The group that was
//! bound last is kept in `local/ports.json` and tried first next time, so the ports do not wander.
//! The same file tells the GUI, `rapp-cli` and `measure-forward` where the local IPC is.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// How many groups are tried.
pub const GROUPS: u16 = 16;
/// In the device's `local/` (its home).
pub const FILE: &str = "ports.json";

/// What `ports.json` holds.
#[derive(Serialize, Deserialize)]
struct Saved {
    port: u16,
    ipc_port: u16,
}

/// Group `k` of `base`: each non-zero port moved up by `2k`; None past 65535.
fn group(base: (u16, u16), k: u16) -> Option<(u16, u16)> {
    let shift = |p: u16| if p == 0 { Some(0) } else { p.checked_add(k.checked_mul(2)?) };
    Some((shift(base.0)?, shift(base.1)?))
}

/// Whether the ports `got` are group `g`: a 0 in the group takes any port.
fn is(g: (u16, u16), got: (u16, u16)) -> bool {
    (g.0 == 0 || g.0 == got.0) && (g.1 == 0 || g.1 == got.1)
}

/// The groups to try, in order: the one `last` is first when it is a group of `base`, then the
/// others from k = 0; a group past 65535 is left out, and none twice.
pub fn candidates(base: (u16, u16), last: Option<(u16, u16)>) -> Vec<(u16, u16)> {
    let mut out: Vec<(u16, u16)> = Vec::new();
    for g in (0..GROUPS).filter_map(|k| group(base, k)) {
        if !out.contains(&g) {
            out.push(g);
        }
    }
    if let Some(i) = last.and_then(|l| out.iter().position(|&g| is(g, l))) {
        let g = out.remove(i);
        out.insert(0, g);
    }
    out
}

/// Which group of `base` the ports `got` are (k, for the log and the default name); 0 when
/// they are none of them.
pub fn shift_of(base: (u16, u16), got: (u16, u16)) -> u16 {
    (0..GROUPS).find(|&k| group(base, k).is_some_and(|g| is(g, got))).unwrap_or(0)
}

/// The ports `ports.json` in `home` holds; None when there is none or it cannot be read.
pub fn read(home: &Path) -> Option<(u16, u16)> {
    let saved: Saved = rapp_net::config::read_json(&home.join(FILE)).ok().flatten()?;
    Some((saved.port, saved.ipc_port))
}

/// `read` for the `--prelogin` instance (root, in the owner's data root): a symlinked
/// `ports.json` is not followed.
pub fn read_nofollow(home: &Path) -> Option<(u16, u16)> {
    let saved: Saved = rapp_net::config::read_json_nofollow(&home.join(FILE)).ok().flatten()?;
    Some((saved.port, saved.ipc_port))
}

/// Keeps the ports bound now in `ports.json` (0600, written to a temporary file first).
pub fn write(home: &Path, got: (u16, u16)) -> anyhow::Result<()> {
    rapp_net::config::write_json(&home.join(FILE), &Saved { port: got.0, ipc_port: got.1 })
}

/// The ports a group list spans, for the error when every group is taken: (lowest, highest) of
/// each of the two.
fn span(groups: &[(u16, u16)]) -> ((u16, u16), (u16, u16)) {
    let lo_hi = |f: fn(&(u16, u16)) -> u16| {
        let ports = groups.iter().map(f);
        (ports.clone().min().unwrap_or(0), ports.max().unwrap_or(0))
    };
    (lo_hi(|g| g.0), lo_hi(|g| g.1))
}

fn in_use(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::AddrInUse
}

/// Binds the peer endpoint (UDP, all interfaces) and the local IPC (TCP 127.0.0.1) on the first
/// of `candidates(base, last)` where both are free. A group where either one is in use is let go
/// whole; any other error ends the start, as before.
pub async fn bind(
    server: &quinn::ServerConfig,
    base: (u16, u16),
    last: Option<(u16, u16)>,
) -> anyhow::Result<(quinn::Endpoint, tokio::net::TcpListener)> {
    use anyhow::Context;
    let groups = candidates(base, last);
    for &(port, ipc_port) in &groups {
        let endpoint = match quinn::Endpoint::server(server.clone(), ([0, 0, 0, 0], port).into()) {
            Ok(e) => e,
            Err(e) if in_use(&e) => continue,
            Err(e) => return Err(e).with_context(|| format!("bind udp port {port}")),
        };
        match tokio::net::TcpListener::bind(("127.0.0.1", ipc_port)).await {
            Ok(listener) => return Ok((endpoint, listener)),
            Err(e) if in_use(&e) => endpoint.close(0u32.into(), b""),
            Err(e) => return Err(e).with_context(|| format!("bind ipc 127.0.0.1:{ipc_port}")),
        }
    }
    let ((p0, pn), (i0, i_n)) = span(&groups);
    anyhow::bail!("UDP {p0}–{pn} / TCP {i0}–{i_n} 都被占用")
}

/// `bind` for the UDP port alone (the `--prelogin` instance, which has no local IPC).
pub async fn bind_udp(server: &quinn::ServerConfig, base: u16, last: Option<u16>) -> anyhow::Result<quinn::Endpoint> {
    use anyhow::Context;
    let groups = candidates((base, 0), last.map(|p| (p, 0)));
    for &(port, _) in &groups {
        match quinn::Endpoint::server(server.clone(), ([0, 0, 0, 0], port).into()) {
            Ok(e) => return Ok(e),
            Err(e) if in_use(&e) => continue,
            Err(e) => return Err(e).with_context(|| format!("bind udp port {port}")),
        }
    }
    let ((p0, pn), _) = span(&groups);
    anyhow::bail!("UDP {p0}–{pn} 都被占用")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> (tempfile::TempDir, quinn::ServerConfig) {
        let dir = tempfile::tempdir().unwrap();
        let id = rapp_wire::Identity::load_or_create(dir.path(), "device").unwrap();
        let server = rapp_wire::tls::device_server_config(&id, &[rapp_wire::tls::ALPN_DEVICE]).unwrap();
        (dir, server)
    }

    /// A base port off rApp's own whose 16 groups (step 2, UDP and the TCP one above) fit.
    fn base() -> u16 {
        loop {
            let p = std::net::UdpSocket::bind("0.0.0.0:0").unwrap().local_addr().unwrap().port();
            if !(22000..22100).contains(&p) && p < 65000 {
                return p;
            }
        }
    }

    #[tokio::test]
    async fn bind_says_the_range_when_every_group_is_taken() {
        let (_dir, server) = server();
        let p = base();
        // Every UDP port of the 16 groups held (one that cannot be held now is tried again later).
        let held: Vec<_> = (0..GROUPS).filter_map(|k| std::net::UdpSocket::bind(("0.0.0.0", p + 2 * k)).ok()).collect();
        if held.len() < GROUPS as usize {
            return;
        }
        let err = bind(&server, (p, p + 1), None).await.unwrap_err().to_string();
        assert_eq!(err, format!("UDP {p}–{} / TCP {}–{} 都被占用", p + 30, p + 1, p + 31));
        let err = bind_udp(&server, p, None).await.unwrap_err().to_string();
        assert_eq!(err, format!("UDP {p}–{} 都被占用", p + 30));
    }

    #[tokio::test]
    async fn bind_udp_moves_past_a_taken_port_and_tries_the_last_first() {
        let (_dir, server) = server();
        let p = base();
        let Ok(hold) = std::net::UdpSocket::bind(("0.0.0.0", p)) else { return };
        if let Ok(ep) = bind_udp(&server, p, None).await {
            assert_eq!(ep.local_addr().unwrap().port(), p + 2);
        }
        drop(hold);
        if let Ok(ep) = bind_udp(&server, p, Some(p + 4)).await {
            assert_eq!(ep.local_addr().unwrap().port(), p + 4);
        }
    }

    #[test]
    fn candidates_from_the_defaults() {
        let c = candidates((22028, 22029), None);
        assert_eq!(c.len(), GROUPS as usize);
        assert_eq!(c[0], (22028, 22029));
        assert_eq!(c[1], (22030, 22031));
        assert_eq!(c[15], (22058, 22059));
    }

    #[test]
    fn candidates_try_the_last_group_first() {
        let c = candidates((22028, 22029), Some((22030, 22031)));
        assert_eq!(c.len(), GROUPS as usize);
        assert_eq!((c[0], c[1], c[2]), ((22030, 22031), (22028, 22029), (22032, 22033)));
        // Not a group of this base (another base, or not a pair): ignored.
        assert_eq!(candidates((22028, 22029), Some((22031, 22032))), candidates((22028, 22029), None));
        assert_eq!(candidates((22028, 22029), Some((22090, 22091))), candidates((22028, 22029), None));
    }

    #[test]
    fn candidates_keep_a_zero_port_zero() {
        let c = candidates((0, 22029), None);
        assert_eq!(c.len(), GROUPS as usize);
        assert_eq!((c[0], c[1], c[15]), ((0, 22029), (0, 22031), (0, 22059)));
        // The system's port for the zero one is not part of the group: (0, 22031) is still found.
        assert_eq!(candidates((0, 22029), Some((51000, 22031)))[0], (0, 22031));
        assert_eq!(candidates((22028, 0), None)[1], (22030, 0));
        assert_eq!(candidates((0, 0), None), vec![(0, 0)]);
        assert_eq!(candidates((0, 0), Some((51000, 52000))), vec![(0, 0)]);
    }

    #[test]
    fn candidates_skip_groups_past_65535() {
        assert_eq!(candidates((65534, 65535), None), vec![(65534, 65535)]);
        let c = candidates((65500, 65501), None);
        assert_eq!(c.last(), Some(&(65530, 65531)));
        assert_eq!(c.len(), 16);
        assert_eq!(candidates((65510, 65511), None).len(), 13);
    }

    #[test]
    fn shift_of_says_which_group() {
        assert_eq!(shift_of((22028, 22029), (22028, 22029)), 0);
        assert_eq!(shift_of((22028, 22029), (22030, 22031)), 1);
        assert_eq!(shift_of((22028, 22029), (22058, 22059)), 15);
        assert_eq!(shift_of((0, 22029), (51000, 22031)), 1);
        assert_eq!(shift_of((0, 0), (51000, 52000)), 0);
        // Not a group of this base.
        assert_eq!(shift_of((22028, 22029), (22031, 22032)), 0);
    }

    #[test]
    fn read_and_write_round_trip_privately() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), None);
        write(dir.path(), (22030, 22031)).unwrap();
        assert_eq!(read(dir.path()), Some((22030, 22031)));
        let mode = std::fs::metadata(dir.path().join(FILE)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let text: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(text, serde_json::json!({"port": 22030, "ipc_port": 22031}));
        for bad in ["{ nope", "[1]", r#"{"port": 22030}"#, r#"{"port": 70000, "ipc_port": 1}"#] {
            std::fs::write(dir.path().join(FILE), bad).unwrap();
            assert_eq!(read(dir.path()), None, "{bad}");
        }
    }
}
