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



#[cfg(test)]
mod tests {
    use super::*;
    use rapp_update::fake::arg_after;
    use rapp_update::runner::{curl, Out};
    use rapp_update::Runner;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    const URL: &str = "https://example.invalid/latest.json";

    /// The network: curl gets `manifest` for `latest.json` and `archive` for anything else (404 without one). Every
    /// other program (tar, df, the new `rapp-service --version`) is the real one.
    struct Net {
        manifest: String,
        archive: Option<PathBuf>,
        asked: Mutex<Vec<String>>,
    }

    impl Runner for Net {
        fn run(&self, prog: &str, args: &[String]) -> std::io::Result<Out> {
            if prog != curl() {
                return SystemRunner.run(prog, args);
            }
            self.asked.lock().unwrap().push(args.last().cloned().unwrap_or_default());
            let o = arg_after(args, "-o").unwrap();
            if o.ends_with("latest.json.tmp") {
                std::fs::write(o, &self.manifest)?;
                return Ok(Out::ok(""));
            }
            match &self.archive {
                Some(a) => std::fs::copy(a, o).map(|_| Out::ok("")),
                None => Ok(Out::fail(22, "The requested URL returned error: 404")),
            }
        }
    }

    /// A version directory whose `rapp-service --version` says `says`.
    fn programs(dir: &Path, says: &str) {
        std::fs::create_dir_all(dir).unwrap();
        for p in headless::PROGRAMS {
            let f = dir.join(p);
            std::fs::write(&f, format!("#!/bin/sh\necho {p} {says}\n")).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// The package of `v` in `at`, and `latest.json` with it as `platform`'s asset, for `version`.
    fn package(at: &Path, v: &str, platform: &str, version: &str) -> (PathBuf, String) {
        let src = at.join("src");
        let _ = std::fs::remove_dir_all(&src);
        programs(&src.join(headless::dir_name(v)), v);
        let tgz = at.join(format!("{}.tar.gz", headless::dir_name(v)));
        let st = std::process::Command::new("tar").arg("-czf").arg(&tgz).arg("-C").arg(&src).arg(headless::dir_name(v)).status();
        assert!(st.unwrap().success());
        let (sha, size) = (rapp_update::sha256_file(&tgz).unwrap(), std::fs::metadata(&tgz).unwrap().len());
        let url = format!("https://example.invalid/{}.tar.gz", headless::dir_name(v));
        let manifest = json!({"version": version, "assets": {platform: {"url": url, "sha256": sha, "size": size}}});
        (tgz, manifest.to_string())
    }

    /// An install root with 0.15.242 running, a `local/` whose `service.json` has `update_url`, and the switcher.
    fn installed(t: &Path, manifest: String, archive: Option<PathBuf>) -> (LinuxSwitcher, Arc<Net>) {
        let root = t.join("opt");
        programs(&root.join("0.15.242"), "0.15.242");
        std::os::unix::fs::symlink("0.15.242", root.join(headless::CURRENT)).unwrap();
        let home = t.join("l");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("service.json"), json!({"update_url": URL}).to_string()).unwrap();
        let net = Arc::new(Net { manifest, archive, asked: Mutex::default() });
        (LinuxSwitcher::with_runner(root, home, t.join("cache"), net.clone()), net)
    }

    /// The phase once the fetch in the background is done with `v`.
    fn fetched(s: &LinuxSwitcher, v: &str) -> Phase {
        s.fetch(v).unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let p = s.status().unwrap().update.unwrap();
            if p.1 != "fetching" {
                return p;
            }
            assert!(Instant::now() < end, "still fetching: {p:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Headless design §5: fetched from `service.json`'s `update_url`, checked, unpacked beside the running version
    /// (which stays current); apply points `current` at it and `previous` at the old one; rollback swaps them back.
    #[test]
    fn fetches_unpacks_switches_and_rolls_back() {
        let t = tempfile::tempdir().unwrap();
        let (tgz, manifest) = package(t.path(), "0.15.243", headless::PLATFORM, "0.15.243");
        let (s, net) = installed(t.path(), manifest, Some(tgz));
        let root = t.path().join("opt");
        assert_eq!(fetched(&s, "0.15.243"), ("0.15.243".into(), "ready", 100, None, false));
        assert_eq!(net.asked.lock().unwrap()[0], URL, "service.json's update_url");
        assert!(root.join("0.15.243/rapp-service").is_file());
        assert_eq!(headless::linked(&root, headless::CURRENT).as_deref(), Some("0.15.242"), "the running one stays");
        assert_eq!(s.status().unwrap().previous, None);
        s.apply("0.15.243", false).unwrap();
        assert_eq!(headless::linked(&root, headless::CURRENT).as_deref(), Some("0.15.243"));
        assert_eq!(s.status().unwrap().previous.as_deref(), Some("0.15.242"));
        s.rollback().unwrap();
        assert_eq!(headless::linked(&root, headless::CURRENT).as_deref(), Some("0.15.242"));
        assert_eq!(headless::linked(&root, headless::PREVIOUS).as_deref(), Some("0.15.243"));
    }

    /// What cannot be installed fails with its reason and leaves no version directory.
    #[test]
    fn a_package_that_cannot_be_had_fails() {
        let t = tempfile::tempdir().unwrap();
        let cases = [
            (headless::PLATFORM, "0.15.244", true, Some("latest.json 换了版本，下次再试")),
            ("macos-arm64", "0.15.243", true, Some("latest.json 里没有这个平台的包")),
            (headless::PLATFORM, "0.15.243", false, None),
        ];
        for (i, (platform, says, archive, why)) in cases.into_iter().enumerate() {
            let at = t.path().join(i.to_string());
            std::fs::create_dir_all(&at).unwrap();
            let (tgz, manifest) = package(&at, "0.15.243", platform, says);
            let (s, _) = installed(&at, manifest, archive.then_some(tgz));
            let (v, phase, _, reason, _) = fetched(&s, "0.15.243");
            assert_eq!((v.as_str(), phase), ("0.15.243", "failed"), "{platform} {says}: {reason:?}");
            assert!(reason.is_some());
            if let Some(why) = why {
                assert_eq!(reason.as_deref(), Some(why));
            }
            assert!(!at.join("opt/0.15.243").exists());
        }
    }

    /// What it says of itself to the updater (`Switcher`): this build's version, the package's asset, no one at the
    /// keyboard, nothing that holds an install up, systemd restarts it, and the version the rollback left.
    #[test]
    fn what_it_tells_the_updater() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = installed(t.path(), String::new(), None);
        let st = s.status().unwrap();
        assert_eq!((st.update, st.previous, st.update_url.as_deref()), (None, None, Some(URL)));
        assert_eq!(st.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(s.feed(), (rapp_update::DEFAULT_URL, "linux-arm64-headless"));
        assert_eq!((s.name(), s.restarts_itself(), s.idle()), ("rapp-service", true, Some(Duration::MAX)));
        assert_eq!(s.procs(Path::new("/nowhere")), Some(Procs { blocking: false, gui: false, stray: false }));
        let root = t.path().join("opt");
        // A previous link whose programs are gone is no previous version.
        std::os::unix::fs::symlink("0.15.241", root.join(headless::PREVIOUS)).unwrap();
        assert_eq!(s.status().unwrap().previous, None);
        assert_eq!(s.failed_version(), None);
        headless::mark_rolled_back(&root, "0.15.243").unwrap();
        assert_eq!(s.failed_version().as_deref(), Some("0.15.243"));
        // No service.json: the default feed.
        std::fs::remove_file(t.path().join("l/service.json")).unwrap();
        assert_eq!((s.status().unwrap().update_url, s.url()), (None, rapp_update::DEFAULT_URL.to_string()));
    }
}
