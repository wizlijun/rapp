//! macOS system mode: the four things that decide whether this Mac can still be reached after a
//! reboot (FileVault, the daemon, the data root before login, power-loss restart). A background
//! task refreshes them at most once a minute; `status()` only copies the last result.

use crate::supervise::Resident;
use rapp_update::Runner;
use serde_json::{json, Value};

/// How often the checks run again.
pub const EVERY: std::time::Duration = std::time::Duration::from_secs(60);

const FDESETUP: &str = "/usr/bin/fdesetup";
const PMSET: &str = "/usr/bin/pmset";

/// `fdesetup status` says FileVault is on (then the disk waits for a password at boot).
pub fn filevault_on(out: &str) -> bool {
    out.contains("FileVault is On")
}

/// The `autorestart` line of `pmset -g`; `None` when the Mac has no such setting (laptops).
pub fn autorestart(out: &str) -> Option<bool> {
    out.lines().find_map(|l| {
        let mut w = l.split_whitespace();
        (w.next() == Some("autorestart")).then(|| w.next() == Some("1"))
    })
}

/// One round of checks. `daemon` is the daemon's `status` reply, `None` if it did not answer.
/// `true` is good for every key except `filevault`. A check that cannot run does not warn.
pub fn compute(runner: &dyn Runner, daemon: Option<&Value>) -> Value {
    let run = |prog: &str, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        runner.run(prog, &args).ok().filter(|o| o.code == 0).map(|o| o.stdout)
    };
    let filevault = run(FDESETUP, &["status"]).is_some_and(|o| filevault_on(&o));
    let autorestart = run(PMSET, &["-g"]).and_then(|o| autorestart(&o)).unwrap_or(true);
    let daemon = daemon.filter(|d| d["ok"] == true);
    json!({
        "filevault": filevault,
        "daemon": daemon.is_some(),
        // No owner yet: there is no data root to read, so `data_readable` is not a warning.
        "owner": daemon.is_some_and(|d| d["owner"].is_object()),
        "data_readable": daemon.is_some_and(|d| d["data_readable"] == true),
        "autorestart": autorestart,
    })
}

/// Adds the last result to a status reply: macOS system mode only, and only once there is one.
pub fn insert(out: &mut Value, resident: Option<Resident>, cached: Option<&Value>) {
    if cfg!(target_os = "macos") && resident == Some(Resident::System) {
        if let Some(c) = cached {
            out["system_checks"] = c.clone();
        }
    }
}

/// Refresh the checks every [`EVERY`]; subscribers hear about it when something changed.
#[cfg(target_os = "macos")]
pub fn spawn(state: std::sync::Arc<crate::state::State>) -> tokio::task::JoinHandle<()> {
    use rapp_svc_macos::{client, paths, proto::Request};
    tokio::spawn(async move {
        loop {
            let runner = state.runner.clone();
            let got = tokio::task::spawn_blocking(move || {
                let d = client::request(&paths::sock_path(), &Request::Status, std::time::Duration::from_secs(1))
                    .ok()
                    .and_then(|r| serde_json::to_value(r).ok());
                compute(runner.as_ref(), d.as_ref())
            })
            .await;
            if let Ok(v) = got {
                let changed = state.system_checks.lock().unwrap().replace(v.clone()) != Some(v);
                if changed {
                    state.notify();
                }
            }
            tokio::time::sleep(EVERY).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_update::fake::FakeRunner;
    use rapp_update::Out;

    const PMSET_DESKTOP: &str = "System-wide power settings:\nCurrently in use:\n standby              0\n autorestart          1\n sleep                0\n";
    const PMSET_OFF: &str = "Currently in use:\n autorestart          0\n womp                 1\n";
    const PMSET_LAPTOP: &str = "Battery Power       -1\nCurrently in use:\n standby              1\n Sleep On Power Button 1\n hibernatemode        3\n";

    #[test]
    fn parsers() {
        assert!(filevault_on("FileVault is On.\n"));
        assert!(!filevault_on("FileVault is Off.\n"));
        assert!(!filevault_on(""));
        assert_eq!(autorestart(PMSET_DESKTOP), Some(true));
        assert_eq!(autorestart(PMSET_OFF), Some(false));
        assert_eq!(autorestart(PMSET_LAPTOP), None);
    }

    #[test]
    fn compute_all_bad() {
        let r = FakeRunner::new()
            .on(FDESETUP, |_| Out::ok("FileVault is On.\n"))
            .on(PMSET, |_| Out::ok(PMSET_OFF));
        let d = json!({"ok": true, "owner": {"uid": 501, "name": "a"}, "data_readable": false});
        assert_eq!(
            compute(&r, Some(&d)),
            json!({"filevault": true, "daemon": true, "owner": true, "data_readable": false, "autorestart": false})
        );
        assert_eq!(
            compute(&r, None),
            json!({"filevault": true, "daemon": false, "owner": false, "data_readable": false, "autorestart": false})
        );
    }

    #[test]
    fn compute_all_good_and_unknowns_do_not_warn() {
        let r = FakeRunner::new()
            .on(FDESETUP, |_| Out::ok("FileVault is Off.\n"))
            .on(PMSET, |_| Out::ok(PMSET_DESKTOP));
        let d = json!({"ok": true, "owner": {"uid": 501, "name": "a"}, "data_readable": true});
        assert_eq!(
            compute(&r, Some(&d)),
            json!({"filevault": false, "daemon": true, "owner": true, "data_readable": true, "autorestart": true})
        );
        // Neither program runs (or fails), and a laptop has no autorestart setting: no warnings.
        let none = FakeRunner::new();
        let good = json!({"filevault": false, "daemon": true, "owner": true, "data_readable": true, "autorestart": true});
        assert_eq!(compute(&none, Some(&d)), good);
        let failing = FakeRunner::new()
            .on(FDESETUP, |_| Out::fail(1, "FileVault is On."))
            .on(PMSET, |_| Out::ok(PMSET_LAPTOP));
        assert_eq!(compute(&failing, Some(&d)), good);
        // A daemon refusing status counts as not answering.
        let refused = json!({"ok": false, "error": "x"});
        assert_eq!(compute(&none, Some(&refused))["daemon"], false);
    }

    /// F10: no owner yet (`owner: null`) → `owner: false`, so the app does not blame the data root.
    #[test]
    fn compute_reports_no_owner() {
        let d = json!({"ok": true, "owner": null, "data_readable": false});
        let c = compute(&FakeRunner::new(), Some(&d));
        assert_eq!(c["owner"], false);
        assert_eq!(c["daemon"], true);
    }

    #[test]
    fn insert_only_in_system_mode_once_known() {
        let c = json!({"filevault": true});
        let mut out = json!({"ok": true});
        insert(&mut out, None, Some(&c));
        insert(&mut out, Some(Resident::User), Some(&c));
        insert(&mut out, Some(Resident::System), None);
        assert!(out.get("system_checks").is_none(), "{out}");
        insert(&mut out, Some(Resident::System), Some(&c));
        if cfg!(target_os = "macos") {
            assert_eq!(out["system_checks"], c);
        } else {
            assert!(out.get("system_checks").is_none());
        }
    }
}
