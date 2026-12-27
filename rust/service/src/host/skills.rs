//! Reliability step 1 E (§8, §8.6): the Host's skills follow rApp's version. Each run of the Host component begins by
//! putting this version's skills in place of those an older rApp wrote (`rapp_patrol::install::refresh`); what the user
//! changed or took away is left. The names of those put in place of older ones wait in `.rapp-host/skills-note.json` and go
//! with the Host's next wake, once: it is not woken for them. Those only installed (none there before) are not said, only
//! logged (§8.6, 森·太一 12-27).

use rapp_patrol::install::{self, Harness, Refreshed};
use serde_json::{json, Value};
use std::path::Path;

/// The harness the Host's start line runs (`HostNow::program`); none for one that is no program's name.
pub(crate) fn harness(program: &str) -> Option<Harness> {
    Harness::parse(program)
}

/// The start of a run: refresh, keep the names of the replaced ones for the note (not those only installed), and the note
/// for the next wake. Blocking: called off the async threads. None for what refresh did when the program is no name.
pub(crate) fn at_start(dir: &Path, program: &str) -> (Option<Result<Refreshed, String>>, Option<String>) {
    let Some(h) = harness(program) else { return (None, install::refreshed_note(dir)) };
    let r = install::refresh(dir, &h);
    if let Ok(done) = &r {
        let _ = install::note_refreshed(dir, &done.replaced);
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

    /// `name`'s skill for Claude Code as an older rApp wrote it: another text, and the record says rApp wrote that one.
    fn make_old(d: &Path, name: &str) {
        let key = format!(".claude/skills/{name}/SKILL.md");
        std::fs::write(d.join(&key), "旧版").unwrap();
        record(d, |r| {
            r.insert(key, json!(rapp_patrol::profile::tag("旧版".as_bytes())));
        });
    }

    /// `name`'s skill for Claude Code never written: no file, nothing in the record.
    fn make_missing(d: &Path, name: &str) {
        let key = format!(".claude/skills/{name}/SKILL.md");
        std::fs::remove_file(d.join(&key)).unwrap();
        record(d, |r| {
            r.remove(&key);
        });
    }

    /// Changes the record of what rApp wrote, `.rapp-host/skills.json`.
    fn record(d: &Path, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
        let p = d.join(".rapp-host/skills.json");
        let mut r: serde_json::Map<String, Value> = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        f(&mut r);
        std::fs::write(&p, Value::Object(r).to_string()).unwrap();
    }

    #[test]
    fn a_start_writes_this_versions_skills_and_keeps_the_note() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let (done, note) = at_start(d, "claude");
        let done = done.unwrap().unwrap();
        assert_eq!(done.installed.len(), install::SKILLS.len());
        assert!(log_fields(&done).is_some());
        assert_eq!(note, None);
        make_old(d, "rapp-host-patrol");
        let (done, note) = at_start(d, "claude");
        assert_eq!(done.unwrap().unwrap().replaced, ["rapp-host-patrol"]);
        assert!(note.as_deref().is_some_and(|n| n.starts_with("rApp 升级后更新了技能：rapp-host-patrol")), "{note:?}");
        // Again: nothing to write, the note still waits for a wake.
        let (done, again) = at_start(d, "claude");
        assert_eq!(log_fields(&done.unwrap().unwrap()), None);
        assert_eq!(again, note);
        let s = state_json(d, "claude");
        assert_eq!(s.as_array().map(Vec::len), Some(install::SKILLS.len()));
        assert!(s.as_array().unwrap().iter().all(|r| r["state"] == "current"), "{s}");
        // No program's name: nothing is written.
        let t = tempfile::tempdir().unwrap();
        assert_eq!(at_start(t.path(), ""), (None, None));
        assert_eq!(state_json(t.path(), ""), Value::Null);
        assert!(!t.path().join(".claude").exists());
    }

    /// §8.6 (森·太一 12-27): skills only installed (the first start, or never there) are logged, not said to the Host.
    #[test]
    fn installing_only_says_nothing() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let (done, note) = at_start(d, "claude");
        let done = done.unwrap().unwrap();
        assert_eq!(done.installed.len(), install::SKILLS.len());
        assert!(done.replaced.is_empty());
        let f = log_fields(&done).unwrap();
        assert_eq!(f["installed"].as_array().map(Vec::len), Some(install::SKILLS.len()), "{f}");
        assert_eq!(note, None);
        assert_eq!(install::refreshed_note(d), None);
        // One more missing later: installed again, still not said.
        make_missing(d, "rapp-host-who");
        let (done, note) = at_start(d, "claude");
        assert_eq!(done.unwrap().unwrap().installed, ["rapp-host-who"]);
        assert_eq!(note, None);
    }

    /// §8.6 (森·太一 12-27): older ones replaced are said; in the same run those only installed are not among the names.
    #[test]
    fn replacing_says_only_the_replaced() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        at_start(d, "claude");
        make_old(d, "rapp-host-patrol");
        make_old(d, "rapp-host-dispatch");
        make_missing(d, "rapp-host-who");
        let (done, note) = at_start(d, "claude");
        let done = done.unwrap().unwrap();
        assert_eq!(done.replaced, ["rapp-host-patrol", "rapp-host-dispatch"]);
        assert_eq!(done.installed, ["rapp-host-who"]);
        assert_eq!(note.as_deref(), Some("rApp 升级后更新了技能：rapp-host-patrol、rapp-host-dispatch，用到时重新读"));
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
