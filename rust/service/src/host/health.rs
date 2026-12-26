//! IPC `host_health` (reliability step 1 §7.7): the Host as `rapp doctor` and `rapp --help` read it. Whether the component
//! is on; the Host it runs, its terminal's status and how long its turn has been at work (and the line it began with, §6.2);
//! whether its program is down as `rapp host send` would say (only the component knows: it writes `State::host_down` at
//! every look); and its skills (§8.3). Read only.

use super::plan::{self, TermRow};
use crate::state::State;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// How long rapp-term may take for the Host's terminal.
const WAIT: Duration = Duration::from_secs(3);

pub async fn reply(state: &Arc<State>) -> Value {
    let on = state.components.is_on("host");
    let (id, device) = {
        let c = state.cfg.lock().unwrap();
        (c.id.clone(), c.name.clone())
    };
    let host = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut v = json!({"ok": true, "on": on, "id": id, "device": device, "host": null, "skills": null});
    let Some(h) = host.filter(|_| on) else { return v };
    let got = crate::term::local(state, &json!({"op": "named", "name": h.name}), WAIT).await;
    let rows: Vec<TermRow> = serde_json::from_value(got["terms"].clone()).unwrap_or_default();
    let row = rows.iter().find(|r| h.term.as_deref() == Some(r.id.as_str())).or(rows.first());
    let now = crate::state::unix_now();
    let ps = row.and_then(|r| r.ps.as_ref());
    let working = row.and_then(|r| plan::working_for(r, now));
    let cause = match (working, row, ps) {
        (Some(_), Some(r), Some(p)) => super::stuck::turn_cause(state, &r.id, p.since).await,
        _ => None,
    };
    let (dir, program) = (h.dir.clone(), h.program.clone());
    let read = super::component::off_thread_for(super::serve::READ_WAIT, move || (profile_name(&dir), super::skills::state_json(&dir, &program))).await;
    let (name, skills) = read.unwrap_or((None, Value::Null));
    v["host"] = json!({
        "name": name.unwrap_or_else(|| h.name.clone()), "term_name": h.name, "dir": h.dir, "program": h.program,
        "term": row.map(|r| r.id.clone()).or(h.term.clone()), "found": row.is_some(),
        "state": ps.map(|p| p.state.clone()), "since": ps.map(|p| p.since),
        "working_secs": working, "working_on": cause,
        "down": state.host_down.load(Ordering::Relaxed),
    });
    v["skills"] = skills;
    v
}

/// The name in the Host's profile; none when it has none.
fn profile_name(dir: &std::path::Path) -> Option<String> {
    rapp_patrol::Config::load(dir).ok()?.profile?.name.filter(|n| !n.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_name_or_none() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(profile_name(t.path()), None);
        std::fs::write(t.path().join("rapp-host.json"), r#"{"profile":{"name":"森·太一"}}"#).unwrap();
        assert_eq!(profile_name(t.path()).as_deref(), Some("森·太一"));
        std::fs::write(t.path().join("rapp-host.json"), r#"{"profile":{"name":"  "}}"#).unwrap();
        assert_eq!(profile_name(t.path()), None);
    }

    /// Off, or on without a Host yet: no `host`, and nothing is asked of rapp-term.
    #[tokio::test]
    async fn off_says_so() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let r = reply(&d.svc.state).await;
        assert_eq!((&r["ok"], &r["on"], &r["host"], &r["skills"]), (&json!(true), &json!(false), &Value::Null, &Value::Null));
    }
}
