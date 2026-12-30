//! The security check's requests between devices (security patrol spec §7.2 items 3–4, plan 2026-12-30 「数据约定」):
//! `sec_findings`, what this computer's own ledger gives, for the computer that sums up; `sec_scan`, `sec_ls` and
//! `sec_act`, what a phone or another computer asks of the one that sums up.
//!
//! The door is `HostGet`'s: a paired key-trusted device only, never a guest (a public computer refuses everything
//! before). The answers name IP addresses, device names and fingerprints: they go to the owner's own devices only.

use super::ledger::Ledger;
use crate::state::{Peer, State};
use rapp_net::line::{err, ok};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use rapp_sec::finding::rank;
use rapp_sec::local::Local;
use rapp_sec::time;
use serde_json::{json, Value};
use std::sync::Arc;

/// `sec_findings`'s `since`: 1 minute to 30 days.
pub const MAX_SINCE_MIN: u32 = 43_200;
/// The answer to a device that may not ask.
pub const REFUSED: &str = "not allowed";
/// The most of a `local` answered, in bytes of JSON: what a reply line may hold (`rapp_net::line::FILES_LINE`), with room.
pub const LOCAL_MAX: usize = 900 * 1024;

/// Why a device may not ask, if it may not: it is not key-trusted, or it is a guest that has not logged in.
pub(crate) fn admitted(keyed: bool, guest: bool) -> Result<(), &'static str> {
    if !keyed {
        return Err("not keyed");
    }
    if guest {
        return Err("guest");
    }
    Ok(())
}

fn op_name(op: &Op) -> &'static str {
    match op {
        Op::SecFindings { .. } => "sec_findings",
        Op::SecScan => "sec_scan",
        Op::SecLs { .. } => "sec_ls",
        Op::SecAct { .. } => "sec_act",
        _ => "",
    }
}

/// The answer to one of the four requests of `peer`.
pub async fn request(state: &Arc<State>, peer: &Peer, op: Op) -> Value {
    if let Err(why) = admitted(peer.fp.is_some(), crate::peer::still_guest(state, peer)) {
        state.log.event(Lvl::Warn, "sec_refused", peer.with_fp8(peer.fields(json!({"op": op_name(&op), "reason": why}))));
        return err(REFUSED);
    }
    match op {
        Op::SecFindings { since } => {
            let ledger = state.sec_ledger.clone();
            let device = state.cfg.lock().unwrap_or_else(|e| e.into_inner()).id.clone().unwrap_or_default();
            match tokio::task::spawn_blocking(move || findings_of(&ledger, since, time::now(), &device)).await {
                Ok(Ok(local)) => ok(json!({"local": local})),
                Ok(Err(e)) => err(&e),
                Err(e) => err(&e.to_string()),
            }
        }
        #[cfg(feature = "full")]
        Op::SecScan => super::engine::scan_for_peer(state).await,
        #[cfg(feature = "full")]
        Op::SecLs { days } => super::engine::ls(state, days, None).await,
        #[cfg(feature = "full")]
        Op::SecAct { id, act, days } => super::engine::act(state, &id, &act, days).await,
        _ => err("unknown op"),
    }
}

/// `sec_findings {since}`: what `ledger` gives of the last `since_min` minutes, as `device`'s.
pub fn findings_of(ledger: &Ledger, since_min: u32, now: u64, device: &str) -> Result<Local, String> {
    if !(1..=MAX_SINCE_MIN).contains(&since_min) {
        return Err(format!("since: 1 to {MAX_SINCE_MIN} minutes"));
    }
    let mut l = ledger.local(now.saturating_sub(u64::from(since_min) * 60));
    l.device = Some(device.to_string());
    Ok(fit(l, LOCAL_MAX))
}

/// `l` in at most `max` bytes of JSON: the oldest counts go first, and the coverage says from when it holds.
pub fn fit(mut l: Local, max: usize) -> Local {
    let size = |l: &Local| serde_json::to_vec(l).map_or(usize::MAX, |v| v.len());
    if size(&l) <= max {
        return l;
    }
    l.counts.sort_by(|a, b| a.hour.cmp(&b.hour));
    // Room for the line of coverage that says so.
    let max = max.saturating_sub(256);
    let mut over = size(&l).saturating_sub(max);
    let mut drop = 0;
    while over > 0 && drop < l.counts.len() {
        over = over.saturating_sub(serde_json::to_vec(&l.counts[drop]).map_or(0, |v| v.len() + 1));
        drop += 1;
    }
    l.counts.drain(..drop);
    // Findings go the lowest first, the oldest of a level first: a 高 is the last to go.
    while size(&l) > max && !l.findings.is_empty() {
        let i = l.findings.iter().enumerate().min_by(|(_, a), (_, b)| rank(&a.level).cmp(&rank(&b.level)).then(a.last.cmp(&b.last))).map_or(0, |(i, _)| i);
        l.findings.remove(i);
    }
    let from = l.counts.first().map(|c| c.hour.clone()).unwrap_or_default();
    l.coverage.push(format!("账太长，只回了 {from} 以后的"));
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_sec::event::Event;

    const T0: u64 = 1_798_592_400; // 2026-12-30T01:00:00Z

    fn refused(t: u64, fp8: &str) -> Event {
        let mut e = Event::new(&time::format(t), "trust");
        (e.fp8, e.peer, e.result, e.reason) = (Some(fp8.into()), Some("27.38.1.2:5000".into()), Some("refused".into()), Some("bad password".into()));
        e
    }

    #[test]
    fn guests_and_unkeyed_are_refused() {
        assert_eq!(admitted(false, false), Err("not keyed"));
        assert_eq!(admitted(true, true), Err("guest"));
        assert_eq!(admitted(false, true), Err("not keyed"));
        assert_eq!(admitted(true, false), Ok(()));
    }

    #[test]
    fn sec_findings_answers_counts_of_the_ledger() {
        let t = tempfile::tempdir().unwrap();
        let l = Ledger::new(t.path().join("sec"));
        for i in 0..4 {
            l.add(refused(T0 + 60 * i, "deadbeef"));
        }
        // Older than asked for.
        l.add(refused(T0 - 3 * 3600, "cafebabe"));
        let got = findings_of(&l, 60, T0 + 600, "123456789").unwrap();
        assert_eq!(got.device.as_deref(), Some("123456789"));
        let n: u64 = got.counts.iter().map(|c| c.n).sum();
        assert_eq!(n, 4, "{got:#?}");
        assert!(got.counts.iter().all(|c| c.fp8 == "deadbeef" && c.ip2 == "27.38.x.x" && c.kind == "trust"));
        // L7: three wrong passwords in 10 minutes.
        assert!(got.findings.iter().any(|f| f.rule.iter().any(|r| r == "L7")), "{:#?}", got.findings);
        let v = serde_json::to_value(&got).unwrap();
        assert!(v["counts"][0]["hour"].is_string() && v["findings"].is_array());
        assert!(findings_of(&l, 0, T0, "d").is_err());
        assert!(findings_of(&l, MAX_SINCE_MIN + 1, T0, "d").is_err());
        assert!(findings_of(&l, MAX_SINCE_MIN, T0, "d").is_ok());
    }

    #[test]
    fn a_long_ledger_is_cut_to_fit() {
        let mut l = Local::default();
        for h in 0..2000u64 {
            l.counts.push(rapp_sec::Count {
                hour: time::format(T0 + h * 3600),
                fp8: "deadbeef".into(),
                ip2: "27.38.x.x".into(),
                kind: "term".into(),
                result: "ok".into(),
                n: 1,
                name: Some("x".repeat(64)),
            });
        }
        let max = 64 * 1024;
        let got = fit(l.clone(), max);
        assert!(serde_json::to_vec(&got).unwrap().len() <= max);
        assert!(got.counts.len() < 2000 && !got.counts.is_empty());
        assert_eq!(got.counts.last(), l.counts.last(), "the newest are kept");
        assert!(got.coverage[0].starts_with("账太长"));
        assert_eq!(fit(Local::default(), max), Local::default());
    }

    fn finding(level: &str, last: &str, size: usize) -> rapp_sec::Finding {
        serde_json::from_value(json!({
            "id": format!("{level}{last}"), "rule": ["L7"], "level": level, "title": "x".repeat(size), "subject": {"mine": false},
            "count": 1, "first": last, "last": last, "evidence": [], "actions": [], "state": "新"
        }))
        .unwrap()
    }

    #[test]
    fn a_cut_drops_the_lowest_findings_first() {
        use rapp_sec::finding::{HIGH, LOW, MEDIUM};
        let l = Local {
            findings: vec![
                finding(HIGH, "2026-12-30T01:00:00Z", 30_000),
                finding(MEDIUM, "2026-12-30T01:00:00Z", 30_000),
                finding(LOW, "2026-12-30T02:00:00Z", 30_000),
                finding(LOW, "2026-12-30T00:00:00Z", 30_000),
            ],
            ..Local::default()
        };
        let lasts = |l: &Local| l.findings.iter().map(|f| (f.level.clone(), f.last.clone())).collect::<Vec<_>>();
        let got = fit(l.clone(), 100 * 1024);
        assert_eq!(lasts(&got), lasts(&l)[..3], "the oldest 低 goes first");
        let got = fit(l.clone(), 64 * 1024);
        assert_eq!(lasts(&got).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), [HIGH, MEDIUM], "then the other 低; 高 stays");
        let got = fit(l, 40 * 1024);
        assert_eq!(lasts(&got).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), [HIGH]);
    }
}
