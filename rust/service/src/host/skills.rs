//! Reliability step 1 E (§8, §8.6): the Host's skills follow rApp's version. Each run of the Host component begins by
//! putting this version's skills in place of those an older rApp wrote (`rapp_patrol::install::refresh`); what the user
//! changed or took away is left. The names written wait in `.rapp-host/skills-note.json` and go with the Host's next wake,
//! once: it is not woken for them.

use rapp_patrol::install::{self, Harness, Refreshed};
use serde_json::{json, Value};
use std::path::Path;

/// The harness the Host's start line runs (`HostNow::program`); none for one that is no program's name.
pub(crate) fn harness(program: &str) -> Option<Harness> {
    Harness::parse(program)
}

/// The start of a run: refresh, keep the names written for the note, and the note for the next wake. Blocking: called off
/// the async threads. None for what refresh did when the program is no name.
pub(crate) fn at_start(dir: &Path, program: &str) -> (Option<Result<Refreshed, String>>, Option<String>) {
    let Some(h) = harness(program) else { return (None, install::refreshed_note(dir)) };
    let r = install::refresh(dir, &h);
    if let Ok(done) = &r {
        let names: Vec<String> = done.replaced.iter().chain(&done.installed).cloned().collect();
        let _ = install::note_refreshed(dir, &names);
    }
    (Some(r), install::refreshed_note(dir))
}

/// The log line `host_skills`: the names, never the texts; none when nothing was written and nothing is the user's.
pub(crate) fn log_fields(done: &Refreshed) -> Option<Value> {
    (done.wrote() || !done.kept.is_empty() || !done.deleted.is_empty())
        .then(|| json!({"replaced": done.replaced, "installed": done.installed, "kept": done.kept, "deleted": done.deleted}))
}

/// The skills as `host_health` gives them, `[{"name","state"}]`; null when the program is no name. Blocking.
pub(crate) fn state_json(dir: &Path, program: &str) -> Value {
    let Some(h) = harness(program) else { return Value::Null };
    json!(install::skills_state(dir, &h).iter().map(|r| json!({"name": r.name, "state": r.state.as_str()})).collect::<Vec<_>>())
}

/// The wake `line` with `note` after it, in at most `WAKE_MAX` bytes; whether the note went in.
pub(crate) fn with_note(line: String, note: Option<&str>) -> (String, bool) {
    match note {
        Some(n) => (rapp_patrol::cut(&format!("{line}；{n}"), rapp_patrol::WAKE_MAX), true),
        None => (line, false),
    }
}

/// `<local>/host-now.json` (reliability step 1 §10.7): the name of the Host's terminal while the component runs a Host,
/// for the terminals started meanwhile; taken away with `None`. Small, on rApp's own disk: written in place.
pub(crate) fn mark_host_now(local: &Path, name: Option<&str>) {
    let p = local.join(rapp_term::ai_start::HOST_NOW);
    match name {
        Some(n) => {
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, json!({"name": n}).to_string()).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
        None => {
            let _ = std::fs::remove_file(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_writes_this_versions_skills_and_keeps_the_note() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let (done, note) = at_start(d, "claude");
        let done = done.unwrap().unwrap();
        assert_eq!(done.installed.len(), 4);
        assert!(log_fields(&done).is_some());
        assert!(note.as_deref().is_some_and(|n| n.starts_with("rApp 升级后更新了技能：rapp-host-patrol")), "{note:?}");
        // Again: nothing to write, the note still waits for a wake.
        let (done, again) = at_start(d, "claude");
        assert_eq!(log_fields(&done.unwrap().unwrap()), None);
        assert_eq!(again, note);
        let s = state_json(d, "claude");
        assert_eq!(s.as_array().map(Vec::len), Some(4));
        assert!(s.as_array().unwrap().iter().all(|r| r["state"] == "current"), "{s}");
        // No program's name: nothing is written.
        let t = tempfile::tempdir().unwrap();
        assert_eq!(at_start(t.path(), ""), (None, None));
        assert_eq!(state_json(t.path(), ""), Value::Null);
        assert!(!t.path().join(".claude").exists());
    }

    #[test]
    fn host_now_is_marked_and_taken_away() {
        let t = tempfile::tempdir().unwrap();
        mark_host_now(t.path(), Some("host"));
        assert_eq!(rapp_term::ai_start::host_now(t.path()).as_deref(), Some("host"));
        mark_host_now(t.path(), None);
        assert_eq!(rapp_term::ai_start::host_now(t.path()), None);
        mark_host_now(t.path(), None);
    }

    #[test]
    fn the_note_rides_on_a_wake() {
        assert_eq!(with_note("巡检：a".into(), None), ("巡检：a".into(), false));
        assert_eq!(with_note("巡检：a".into(), Some("n")), ("巡检：a；n".into(), true));
        let (long, went) = with_note("中".repeat(1100), Some("n"));
        assert!(went && long.len() <= rapp_patrol::WAKE_MAX);
    }
}
