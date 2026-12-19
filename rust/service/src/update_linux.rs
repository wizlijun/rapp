//! The headless Linux package's updater (headless design §5), behind the same [`Switcher`] the Windows `rapp-svc` and
//! the macOS `rapp-daemon` stand behind. It fetches the `linux-arm64-headless` item of `latest.json`, checks it,
//! unpacks it next to the running version (`<root>/<version>`), has the new service say its version, and on apply
//! points `<root>/current` at it; the service then exits and systemd starts the new one ([`Switcher::restarts_itself`]).
//! A version that keeps crashing is put back by systemd (`OnFailure=rapp-rollback.service`), which leaves
//! `<root>/rolled-back` ([`Switcher::failed_version`]).
//!
//! "Nobody is using it": there is no keyboard or screen here, so the machine is always idle; terminals (in tmux) and
//! everything else never hold an install up. What still holds an automatic install up is the service's own rule:
//! someone connected from far away in the last `quiet`, or a remote window open.

use crate::{Procs, SvcUpdate, Switcher};
use rapp_update::{headless, said, Runner, SystemRunner};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Phase = (String, &'static str, u8, Option<String>, bool);

pub struct LinuxSwitcher {
    root: PathBuf,
    /// The service's `local/`, for `service.json`'s `update_url`.
    home: PathBuf,
    cache: PathBuf,
    runner: Arc<dyn Runner>,
    phase: Arc<Mutex<Option<Phase>>>,
}

impl LinuxSwitcher {
    pub fn new(root: PathBuf, home: PathBuf, cache: PathBuf) -> Self {
        Self::with_runner(root, home, cache, Arc::new(SystemRunner))
    }

    pub fn with_runner(root: PathBuf, home: PathBuf, cache: PathBuf, runner: Arc<dyn Runner>) -> Self {
        LinuxSwitcher { root, home, cache, runner, phase: Arc::default() }
    }

    /// `service.json`'s `update_url`, read on every use as the Mac service reads it.
    fn update_url(&self) -> Option<String> {
        rapp_net::config::read_json::<crate::config::Config>(&self.home.join("service.json")).ok().flatten()?.update_url
    }

    fn url(&self) -> String {
        self.update_url().unwrap_or_else(|| rapp_update::DEFAULT_URL.to_string())
    }
}

/// Fetch, check and unpack `version` into `root`. Err: why not, for `update_failed`.
fn fetch_and_unpack(
    r: &dyn Runner,
    url: &str,
    cache: &Path,
    root: &Path,
    version: &str,
    proxy: Option<&str>,
    progress: &dyn Fn(u8),
) -> Result<(), String> {
    let say = |code: &str, zh: &str| said::say(code, serde_json::json!({}), zh);
    let m = rapp_update::fetch_manifest_for_with_proxy(r, url, cache, headless::PLATFORM, proxy)?
        .ok_or_else(|| say("upd_no_platform_pkg", "latest.json 里没有这个平台的包"))?;
    if rapp_update::canonical_version(&m.version) != rapp_update::canonical_version(version) {
        return Err(say("upd_manifest_changed", "latest.json 换了版本，下次再试"));
    }
    progress(5);
    let (file, _) = rapp_update::download_with_proxy(r, cache, &m, proxy).map_err(|f| f.reason)?;
    progress(90);
    headless::unpack(r, &file, root, version)?;
    Ok(())
}

impl Switcher for LinuxSwitcher {
    fn status(&self) -> Option<SvcUpdate> {
        let previous = headless::linked(&self.root, headless::PREVIOUS)
            .filter(|v| self.root.join(v).join("rapp-service").is_file());
        Some(SvcUpdate {
            update: self.phase.lock().unwrap().clone(),
            previous,
            update_url: self.update_url(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }

    fn fetch(&self, version: &str) -> Result<(), String> {
        self.fetch_with_proxy(version, None)
    }

    /// Runs in the background; the updater polls [`Switcher::status`] for `ready` or `failed`.
    fn fetch_with_proxy(&self, version: &str, proxy: Option<&str>) -> Result<(), String> {
        let v = version.to_string();
        *self.phase.lock().unwrap() = Some((v.clone(), "fetching", 0, None, false));
        let (r, url, cache, root, phase) =
            (self.runner.clone(), self.url(), self.cache.clone(), self.root.clone(), self.phase.clone());
        let proxy = proxy.map(str::to_string);
        std::thread::spawn(move || {
            let progress = |p: u8| {
                if let Some(ph) = phase.lock().unwrap().as_mut().filter(|ph| ph.0 == v) {
                    ph.2 = p;
                }
            };
            let done = fetch_and_unpack(&*r, &url, &cache, &root, &v, proxy.as_deref(), &progress);
            *phase.lock().unwrap() = Some(match done {
                Ok(()) => (v, "ready", 100, None, false),
                Err(e) => (v, "failed", 0, Some(e), false),
            });
        });
        Ok(())
    }

    fn apply(&self, version: &str, _confirm: bool) -> Result<(), String> {
        headless::switch_to(&self.root, version)
    }

    fn rollback(&self) -> Result<(), String> {
        headless::roll_back(&self.root).map(|_| ())
    }

    fn name(&self) -> &'static str {
        "rapp-service"
    }

    fn feed(&self) -> (&'static str, &'static str) {
        (rapp_update::DEFAULT_URL, headless::PLATFORM)
    }

    /// No keyboard or screen: never "someone is at this machine".
    fn idle(&self) -> Option<Duration> {
        Some(Duration::MAX)
    }

    /// Terminals in tmux and the CLI never hold an install up; nothing else of the package runs.
    fn procs(&self, _install: &Path) -> Option<Procs> {
        Some(Procs { blocking: false, gui: false, stray: false })
    }

    fn reopen_gui(&self, _version_dir: &Path) {}

    fn restarts_itself(&self) -> bool {
        true
    }

    fn failed_version(&self) -> Option<String> {
        headless::rolled_back(&self.root)
    }
}

