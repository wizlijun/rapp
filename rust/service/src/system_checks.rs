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

/// The headless Linux package (Linux alignment check #6): what decides whether this machine comes back after a reboot
/// and works on: `rapp.service` enabled and running (said only when systemd started this service, `systemd`), no
/// version put back by the automatic rollback (`rolled_back`: the one it left), tmux (the terminals' window) there, the
/// clock set by the network. `true` is good for every key but `rolled_back`; one that cannot be told does not warn.
pub fn compute_linux(runner: &dyn Runner, systemd: bool, rolled_back: Option<&str>) -> Value {
    let said = |prog: &str, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        runner.run(prog, &args).ok().map(|o| o.stdout.trim().to_string())
    };
    let mut v = json!({
        "os": "linux",
        "rolled_back": rolled_back.is_some(),
        "tmux": runner.run("tmux", &["-V".to_string()]).is_ok_and(|o| o.code == 0),
        "ntp": said("timedatectl", &["show", "-p", "NTPSynchronized", "--value"]).as_deref() != Some("no"),
    });
    if systemd {
        v["unit_enabled"] = json!(!matches!(said("systemctl", &["is-enabled", UNIT]).as_deref(), Some("disabled" | "masked")));
        v["unit_active"] = json!(!matches!(said("systemctl", &["is-active", UNIT]).as_deref(), Some("inactive" | "failed")));
    }
    v
}

/// The headless package's unit (`scripts/linux-headless/rapp.service`).
const UNIT: &str = "rapp.service";

/// The Linux desktop's user unit (gui/lib/service_control.dart).
const USER_UNIT: &str = "rapp-service.service";

/// The Linux desktop (linux-parity #15): the user service enabled and running (said only when systemd started this one,
/// `systemd`), bubblewrap and socat there (the Host's sandbox, host/check.rs), the clock set by the network. `true` is
/// good for every key; one that cannot be told does not warn, a sandbox program that is not there does.
pub fn compute_desktop(runner: &dyn Runner, systemd: bool) -> Value {
    let said = |prog: &str, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        runner.run(prog, &args).ok().map(|o| o.stdout.trim().to_string())
    };
    let here = |prog: &str, arg: &str| runner.run(prog, &[arg.to_string()]).is_ok_and(|o| o.code == 0);
    let mut v = json!({
        "os": "linux",
        "desktop": true,
        "bwrap": here("bwrap", "--version"),
        "socat": here("socat", "-V"),
        "ntp": said("timedatectl", &["show", "-p", "NTPSynchronized", "--value"]).as_deref() != Some("no"),
    });
    if systemd {
        v["unit_enabled"] = json!(!matches!(said("systemctl", &["--user", "is-enabled", USER_UNIT]).as_deref(), Some("disabled" | "masked")));
        v["unit_active"] = json!(!matches!(said("systemctl", &["--user", "is-active", USER_UNIT]).as_deref(), Some("inactive" | "failed")));
    }
    v
}

/// Adds the last result to a status reply: macOS system mode, or Linux (only the headless package makes them), and only
/// once there is one.
pub fn insert(out: &mut Value, resident: Option<Resident>, cached: Option<&Value>) {
    if cfg!(target_os = "macos") && resident == Some(Resident::System) || cfg!(target_os = "linux") {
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

/// The Linux desktop: refresh [`compute_desktop`] every [`EVERY`] (linux-parity #15).
#[cfg(all(target_os = "linux", not(feature = "headless")))]
pub fn spawn_desktop(state: std::sync::Arc<crate::state::State>) -> tokio::task::JoinHandle<()> {
    let systemd = std::env::var_os("INVOCATION_ID").is_some_and(|v| !v.is_empty());
    tokio::spawn(async move {
        loop {
            let runner = state.runner.clone();
            let got = tokio::task::spawn_blocking(move || compute_desktop(runner.as_ref(), systemd)).await;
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

/// The headless Linux package: refresh [`compute_linux`] every [`EVERY`]; `root` is the install root (`/opt/rapp`),
/// where the automatic rollback leaves its mark.
#[cfg(all(target_os = "linux", feature = "headless"))]
pub fn spawn_linux(state: std::sync::Arc<crate::state::State>, root: std::path::PathBuf) -> tokio::task::JoinHandle<()> {
    let systemd = std::env::var_os("INVOCATION_ID").is_some_and(|v| !v.is_empty());
    tokio::spawn(async move {
        loop {
            let (runner, root) = (state.runner.clone(), root.clone());
            let got = tokio::task::spawn_blocking(move || {
                compute_linux(runner.as_ref(), systemd, rapp_update::headless::rolled_back(&root).as_deref())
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
        // Linux: the headless package's checks, whenever there are some (only it makes them).
        assert_eq!(out.get("system_checks").is_some(), cfg!(target_os = "linux"), "{out}");
        insert(&mut out, Some(Resident::System), Some(&c));
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            assert_eq!(out["system_checks"], c);
        } else {
            assert!(out.get("system_checks").is_none());
        }
    }

    /// Linux alignment check #6: the headless package's unit enabled and running, no version put back, tmux there, the
    /// clock set by the network. One that cannot be told does not warn; tmux that is not there does.
    #[test]
    fn linux_checks() {
        let good = FakeRunner::new()
            .on("systemctl", |a| Out::ok(if a[0] == "is-enabled" { "enabled\n" } else { "active\n" }))
            .on("tmux", |_| Out::ok("tmux 3.2a\n"))
            .on("timedatectl", |_| Out::ok("yes\n"));
        let all = json!({"os": "linux", "unit_enabled": true, "unit_active": true, "rolled_back": false, "tmux": true, "ntp": true});
        assert_eq!(compute_linux(&good, true, None), all);
        let bad = FakeRunner::new()
            .on("systemctl", |a| Out { code: 3, stdout: if a[0] == "is-enabled" { "disabled\n" } else { "failed\n" }.into(), stderr: String::new() })
            .on("timedatectl", |_| Out::ok("no\n"));
        assert_eq!(
            compute_linux(&bad, true, Some("0.15.300")),
            json!({"os": "linux", "unit_enabled": false, "unit_active": false, "rolled_back": true, "tmux": false, "ntp": false})
        );
        // Not started by systemd (--no-systemd): nothing of the unit is said. No systemctl or timedatectl: no warning.
        let none = FakeRunner::new().on("tmux", |_| Out::ok("tmux 3.0a\n"));
        assert_eq!(compute_linux(&none, false, None), json!({"os": "linux", "rolled_back": false, "tmux": true, "ntp": true}));
        assert_eq!(compute_linux(&none, true, None), all);
    }

    /// The Linux desktop (linux-parity #15): the user service enabled and running (said only when systemd started this
    /// one), bubblewrap and socat there (the Host's sandbox), the clock set by the network. One that cannot be told does
    /// not warn; a sandbox program that is not there does.
    #[test]
    fn linux_desktop_checks() {
        let good = FakeRunner::new()
            .on("systemctl", |a| {
                assert_eq!((a[0].as_str(), a[2].as_str()), ("--user", "rapp-service.service"), "{a:?}");
                Out::ok(if a[1] == "is-enabled" { "enabled\n" } else { "active\n" })
            })
            .on("bwrap", |_| Out::ok("bubblewrap 0.11.0\n"))
            .on("socat", |_| Out::ok("socat version 1.8\n"))
            .on("timedatectl", |_| Out::ok("yes\n"));
        let all = json!({"os": "linux", "desktop": true, "unit_enabled": true, "unit_active": true, "bwrap": true, "socat": true, "ntp": true});
        assert_eq!(compute_desktop(&good, true), all);
        let bad = FakeRunner::new()
            .on("systemctl", |a| Out { code: 3, stdout: if a[1] == "is-enabled" { "disabled\n" } else { "failed\n" }.into(), stderr: String::new() })
            .on("timedatectl", |_| Out::ok("no\n"));
        assert_eq!(
            compute_desktop(&bad, true),
            json!({"os": "linux", "desktop": true, "unit_enabled": false, "unit_active": false, "bwrap": false, "socat": false, "ntp": false})
        );
        assert_eq!(compute_desktop(&bad, false).get("unit_enabled"), None, "not started by systemd: the unit is not said");
    }
}
