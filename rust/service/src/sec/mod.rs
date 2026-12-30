//! The security check's engine in the service, phase 1 (spec 2026-12-28-rapp-security-patrol-design §9): IPC
//! `sec_scan` asks the relay for this device's tenant's digest (`audit_digest`), runs the rules on it with what this
//! machine knows of its devices, and answers the report.
//!
//! The report names IP addresses, device names and fingerprints: it goes to the local IPC only, never to the center,
//! an emit, the group chat or the who directory (spec §6.6). Phase 1 sends nothing anywhere.

#[cfg(feature = "full")]
pub mod crew;
#[cfg(feature = "full")]
pub mod engine;
pub mod ledger;
pub mod notify;
pub mod ops;
pub mod revoke;
#[cfg(feature = "full")]
pub mod sched;

use crate::state::State;
use rapp_net::line::{err, ok};
use rapp_sec::digest::{Digest, MAX_SINCE_MIN};
use rapp_sec::{scan, Known, Report};
use rapp_wire::Key;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// When `since` is not given: the last day.
pub const DEFAULT_SINCE_MIN: u32 = 1440;
/// Pages of a digest asked for at most (2000 groups each).
pub const MAX_PAGES: usize = 10;

pub const NO_RELAY: &str = "没有设中继，查不到中继那边";
pub const OLD_RELAY: &str = "中继还没升级，查不到中继那边";
pub const LIMITED: &str = "一分钟里问中继太多次了，过一分钟再查";

/// What asking the relay gave.
pub enum Got {
    Digest(Digest),
    NoRelay,
    /// It does not know `audit_digest` (`bad request`).
    Old,
    /// It said `limit`: asked too often (twice a minute per device).
    Limited,
    Failed(String),
}

/// The relay answered `text` (`RelaySaid`).
fn said(e: &anyhow::Error, text: &str) -> bool {
    e.chain().any(|c| c.to_string() == text)
}

/// The relay's answer for an old relay.
fn is_old(e: &anyhow::Error) -> bool {
    said(e, "bad request")
}

fn road(state: &State) -> Option<(String, Key)> {
    let cfg = state.cfg.lock().unwrap_or_else(|e| e.into_inner());
    Some((cfg.relay.clone()?, cfg.key.as_deref()?.parse().ok()?))
}

/// The tenant's digest of the last `since_min` minutes, every page of it (at most `MAX_PAGES`).
pub async fn fetch(state: &State, since_min: u32) -> Got {
    let Some((addr, key)) = road(state) else { return Got::NoRelay };
    let mut all: Option<Digest> = None;
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let v = match state.outbound.audit_digest(&addr, &key, since_min, cursor.as_deref()).await {
            Ok(v) => v,
            Err(e) => match all {
                None if is_old(&e) => return Got::Old,
                None if said(&e, "limit") => return Got::Limited,
                None => return Got::Failed(format!("{e:#}")),
                // The pages so far: the report says it is only part.
                Some(mut a) => {
                    a.truncated = true;
                    return Got::Digest(a);
                }
            },
        };
        let page: Digest = match serde_json::from_value(v) {
            Ok(d) => d,
            Err(e) => return Got::Failed(format!("bad reply: {e}")),
        };
        cursor = page.cursor.clone();
        match all.as_mut() {
            None => all = Some(page),
            Some(a) => a.extend(page),
        }
        if cursor.is_none() {
            break;
        }
    }
    Got::Digest(all.unwrap_or_default())
}

/// The report of what the relay gave; what could not be looked at goes into its coverage.
pub fn report_of(got: Got, known: &Known) -> Report {
    match got {
        Got::Digest(d) => scan(&d, known, "中继摘要"),
        Got::NoRelay => Report { findings: Vec::new(), coverage: vec![NO_RELAY.into()] },
        Got::Old => Report { findings: Vec::new(), coverage: vec![OLD_RELAY.into()] },
        Got::Limited => Report { findings: Vec::new(), coverage: vec![LIMITED.into()] },
        Got::Failed(e) => Report { findings: Vec::new(), coverage: vec![format!("中继没有回答（{e}），查不到中继那边")] },
    }
}

/// What this machine knows of the family's devices (spec §4.5): their names by ID (the center's list, the hosts
/// added here, the devices paired here), and their fingerprints (this one, the hosts with one, the paired devices).
pub fn known(state: &State) -> Known {
    let mut names: HashMap<String, String> = HashMap::new();
    let mut mine: HashSet<String> = HashSet::from([state.identity.fp.to_string()]);
    for (fp, name) in state.paired.list() {
        if let Some(id) = state.paired.id_of(&fp) {
            names.insert(id, name);
        }
        mine.insert(fp.to_string());
    }
    for h in crate::pipe::known_hosts(&state.home) {
        if let Some(fp) = h.fp {
            mine.insert(fp.to_string());
        }
        names.insert(h.id, h.name);
    }
    names.extend(rapp_ports::center_names(&state.home));
    Known { names, mine, since: None }
}

fn since_of(cmd: &Value) -> Result<u32, Value> {
    match cmd.get("since") {
        None | Some(Value::Null) => Ok(DEFAULT_SINCE_MIN),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (1..=MAX_SINCE_MIN).contains(n))
            .ok_or_else(|| err(&format!("since: 1 to {MAX_SINCE_MIN} minutes"))),
    }
}

#[cfg(feature = "full")]
fn days_of(cmd: &Value) -> Result<Option<u32>, Value> {
    match cmd.get("days") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).map(Some).ok_or_else(|| err("days: a number")),
    }
}

/// The IPC of the security check, on this computer (plan 2026-12-30 「数据约定」): `sec_status`, `sec_ls`, `sec_show`,
/// `sec_scan`, `sec_on`, `sec_off`, `sec_ok`, `sec_quiet`, `sec_mine`, `sec_act`. The owner's token of those that change
/// something is checked before (`ipc::OWNER_ONLY`); those with `device` went to that device before.
#[cfg(feature = "full")]
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let s = |k: &str| cmd[k].as_str().unwrap_or("");
    let days = match days_of(cmd) {
        Ok(d) => d,
        Err(e) => return e,
    };
    match s("cmd") {
        "sec_status" => ok(engine::status(state).await),
        "sec_ls" => engine::ls(state, days, cmd["level"].as_str()).await,
        "sec_show" => engine::show(state, s("id")).await,
        "sec_scan" => {
            let since = match since_of(cmd) {
                Ok(n) => n,
                Err(e) => return e,
            };
            if engine::summing(state) {
                return engine::scan_now(state).await;
            }
            // Not the computer that sums up: phase 1's report of the relay only.
            let report = report_of(fetch(state, since).await, &known(state));
            ok(json!({"report": report, "relay_only": true, "status": engine::status(state).await}))
        }
        "sec_on" => sched::on(state, cmd).await,
        "sec_off" => sched::off(state).await,
        "sec_ok" => engine::act(state, s("id"), "ok", days).await,
        "sec_quiet" => engine::act(state, s("id"), "quiet", None).await,
        "sec_mine" => engine::mine(state, s("fp8")),
        "sec_act" => engine::act(state, s("id"), s("act"), days).await,
        _ => err("unknown cmd"),
    }
}

/// IPC `sec_scan` `{since?: minutes}`: the report now (the build without the engine).
#[cfg(not(feature = "full"))]
pub async fn scan_ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let since = match since_of(cmd) {
        Ok(n) => n,
        Err(e) => return e,
    };
    let got = fetch(state, since).await;
    let report = report_of(got, &known(state));
    ok(json!({"report": report}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_relay_says_not_upgraded() {
        // Spec §10 item 12: an old relay does not know the request; the scan ends, and says why it saw nothing there.
        let r = report_of(Got::Old, &Known::default());
        assert!(r.findings.is_empty());
        assert_eq!(r.coverage, [OLD_RELAY]);
        assert!(r.coverage[0].contains("中继还没升级"));
        assert!(is_old(&anyhow::Error::new(rapp_conn::relay::RelaySaid("bad request".into()))));
        assert!(!is_old(&anyhow::anyhow!("relay unreachable: timed out")));
        assert_eq!(report_of(Got::NoRelay, &Known::default()).coverage, [NO_RELAY]);
        assert_eq!(report_of(Got::Limited, &Known::default()).coverage, [LIMITED]);
        assert!(said(&anyhow::Error::new(rapp_conn::relay::RelaySaid("limit".into())), "limit"));
        assert!(report_of(Got::Failed("x".into()), &Known::default()).coverage[0].contains("中继没有回答"));
    }

    #[test]
    fn a_digest_is_scanned() {
        let s = rapp_sec::sample::today();
        let (d, _) = rapp_sec::digest::from_export(&s.lines, None).unwrap();
        let r = report_of(Got::Digest(d), &Known::default());
        assert_eq!(r.findings.len(), 1);
        assert_eq!(r.findings[0].evidence[0].source, "中继摘要");
    }
}
