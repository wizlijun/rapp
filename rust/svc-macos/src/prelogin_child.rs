//! The `rapp-service --prelogin` child: how it is launched, stopped and restarted.

use crate::paths::BACKOFF_MAX;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch, Notify};

/// A child that ran this long counts as healthy: the next crash starts the backoff over.
pub const BACKOFF_RESET_AFTER: Duration = Duration::from_secs(60);

/// After SIGKILL, give up waiting for the reap after this long (the caller holds the supervisor).
pub const KILL_WAIT: Duration = Duration::from_secs(5);

/// What to launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub exe: PathBuf,
    pub occupied: bool,
    pub data_root: PathBuf,
    pub log_dir: PathBuf,
    /// The owner's config dir (`rapp_net::config::platform_config_dir` for the owner), where the app lock's
    /// public-computer marker lives: the child (root, `HOME=/var/root`) cannot find it by itself.
    pub marker_dir: Option<PathBuf>,
    /// Where its security event ledger goes (`paths::SEC_DIR`): never the owner's data root, which root only reads.
    pub sec_dir: PathBuf,
}

/// `--prelogin [--occupied] --resident system`.
pub fn args(occupied: bool) -> Vec<&'static str> {
    let mut a = vec!["--prelogin"];
    if occupied {
        a.push("--occupied");
    }
    a.extend(["--resident", "system"]);
    a
}

/// The whole environment of the child (set after `env_clear`).
pub fn env(spec: &Spec) -> Vec<(&'static str, PathBuf)> {
    let mut env = vec![
        ("RAPP_HOME", spec.data_root.clone()),
        ("RAPP_LOG_DIR", spec.log_dir.clone()),
        ("HOME", PathBuf::from("/var/root")),
        ("PATH", PathBuf::from("/usr/bin:/bin:/usr/sbin:/sbin")),
        ("RAPP_SEC_EVENTS_DIR", spec.sec_dir.clone()),
    ];
    env.extend(spec.marker_dir.clone().map(|d| ("RAPP_MARKER_DIR", d)));
    env
}

/// `prelogin.log`, the child's stdout and stderr: moved to `prelogin.log.1` once over
/// [`crate::logfile::LOG_MAX`] (checked at every start), never opened through a symlink.
fn log_file(log_dir: &Path) -> io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::create_dir_all(log_dir)?;
    let path = log_dir.join("prelogin.log");
    crate::logfile::rotate_if_over(&path, crate::logfile::LOG_MAX);
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
}

/// A running (or just exited) prelogin child. Dropping it kills the process.
pub struct Child {
    pid: i32,
    spec: Spec,
    started: Instant,
    sig: mpsc::UnboundedSender<i32>,
    done: watch::Receiver<Option<String>>,
}

impl Child {
    /// Launch; `on_exit` is notified when the process ends (it is reaped by then).
    pub fn start(spec: &Spec, on_exit: Arc<Notify>) -> io::Result<Child> {
        let mut cmd = tokio::process::Command::new(&spec.exe);
        cmd.args(args(spec.occupied)).env_clear();
        for (k, v) in env(spec) {
            cmd.env(k, v);
        }
        cmd.stdin(std::process::Stdio::null());
        match log_file(&spec.log_dir) {
            Ok(f) => {
                let f2 = f.try_clone()?;
                cmd.stdout(f).stderr(f2);
            }
            Err(_) => {
                cmd.stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
            }
        }
        cmd.kill_on_drop(true);
        let mut child = cmd.spawn()?;
        let pid = child.id().map(|p| p as i32).unwrap_or(-1);
        let (sig, mut sig_rx) = mpsc::unbounded_channel::<i32>();
        let (done_tx, done) = watch::channel(None);
        tokio::spawn(async move {
            let status = loop {
                tokio::select! {
                    st = child.wait() => break st,
                    sig = sig_rx.recv() => {
                        // A dropped handle means nobody supervises this child any more:
                        // kill it once and wait for the reap (the channel stays closed).
                        let last = sig.is_none();
                        // `id()` is Some only while the child is not reaped, so the pid is ours.
                        if let Some(pid) = child.id() {
                            // SAFETY: kill(2) on our own unreaped child; no memory involved.
                            unsafe { libc::kill(pid as libc::pid_t, sig.unwrap_or(libc::SIGKILL)) };
                        }
                        if last {
                            break child.wait().await;
                        }
                    }
                }
            };
            let desc = match status {
                Ok(s) => s.to_string(),
                Err(e) => format!("wait failed: {e}"),
            };
            let _ = done_tx.send(Some(desc));
            on_exit.notify_one();
        });
        Ok(Child {
            pid,
            spec: spec.clone(),
            started: Instant::now(),
            sig,
            done,
        })
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }

    pub fn spec(&self) -> &Spec {
        &self.spec
    }

    pub fn ran(&self) -> Duration {
        self.started.elapsed()
    }

    /// How it ended, once it has.
    pub fn exited(&self) -> Option<String> {
        self.done.borrow().clone()
    }

    /// SIGTERM, then SIGKILL after `grace`; returns once the process is reaped, or after
    /// `KILL_WAIT` more if even SIGKILL does not end it.
    pub async fn stop(mut self, grace: Duration) -> String {
        if let Some(d) = self.exited() {
            return d;
        }
        let _ = self.sig.send(libc::SIGTERM);
        if let Ok(Ok(d)) = tokio::time::timeout(grace, self.done.wait_for(Option::is_some)).await {
            return d.clone().unwrap_or_default();
        }
        let _ = self.sig.send(libc::SIGKILL);
        match tokio::time::timeout(KILL_WAIT, self.done.wait_for(Option::is_some)).await {
            Ok(Ok(d)) => d.clone().unwrap_or_default(),
            Ok(Err(_)) => "gone".into(),
            Err(_) => format!("still running {KILL_WAIT:?} after SIGKILL; gave up waiting"),
        }
    }
}

/// Restart delays: `first`, doubling, capped at `BACKOFF_MAX`.
#[derive(Debug)]
pub struct Backoff {
    first: Duration,
    fails: u32,
}

impl Backoff {
    pub fn new(first: Duration) -> Self {
        Backoff { first, fails: 0 }
    }

    /// The child ended after running `ran`: how long to wait before the next start.
    pub fn after_exit(&mut self, ran: Duration) -> Duration {
        if ran >= BACKOFF_RESET_AFTER {
            self.fails = 0;
        }
        let d = self
            .first
            .saturating_mul(1u32 << self.fails.min(20))
            .min(BACKOFF_MAX);
        self.fails = self.fails.saturating_add(1);
        d
    }

    pub fn reset(&mut self) {
        self.fails = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prelogin_log_is_capped_and_not_followed() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("prelogin.log");
        std::fs::File::create(&p).unwrap().set_len(crate::logfile::LOG_MAX + 1).unwrap();
        log_file(d.path()).unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().len(), 0);
        assert!(d.path().join("prelogin.log.1").exists());
        std::fs::remove_file(&p).unwrap();
        let target = d.path().join("elsewhere");
        std::os::unix::fs::symlink(&target, &p).unwrap();
        assert!(log_file(d.path()).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn env_names_the_owners_marker_dir_when_known() {
        let mut spec = Spec { exe: "x".into(), occupied: false, data_root: "/r".into(), log_dir: "/l".into(), marker_dir: None, sec_dir: "/s".into() };
        assert!(env(&spec).iter().all(|(k, _)| *k != "RAPP_MARKER_DIR"));
        spec.marker_dir = Some("/Users/b/Library/Application Support/rapp".into());
        assert!(env(&spec).contains(&("RAPP_MARKER_DIR", PathBuf::from("/Users/b/Library/Application Support/rapp"))));
    }

    #[test]
    fn env_points_the_ledger_away_from_the_owners_data_root() {
        let spec = Spec { exe: "x".into(), occupied: false, data_root: "/Users/b/rapp".into(), log_dir: "/l".into(), marker_dir: None, sec_dir: "/Library/Application Support/rapp/sec".into() };
        let env = env(&spec);
        assert!(env.contains(&("RAPP_SEC_EVENTS_DIR", PathBuf::from("/Library/Application Support/rapp/sec"))), "{env:?}");
        // Nothing the child is given puts its ledger under the owner's data root.
        let sec = env.iter().find(|(k, _)| *k == "RAPP_SEC_EVENTS_DIR").unwrap();
        assert!(!sec.1.starts_with(&spec.data_root));
    }

    #[test]
    fn args_table() {
        assert_eq!(args(false), ["--prelogin", "--resident", "system"]);
        assert_eq!(
            args(true),
            ["--prelogin", "--occupied", "--resident", "system"]
        );
    }

    #[test]
    fn backoff_doubles_caps_and_resets() {
        let s = Duration::from_secs;
        let mut b = Backoff::new(s(1));
        let got: Vec<_> = (0..8).map(|_| b.after_exit(s(0))).collect();
        assert_eq!(got, [s(1), s(2), s(4), s(8), s(16), s(32), s(60), s(60)]);
        assert_eq!(b.after_exit(BACKOFF_RESET_AFTER), s(1));
        assert_eq!(b.after_exit(s(0)), s(2));
        b.reset();
        assert_eq!(b.after_exit(s(0)), s(1));
        for _ in 0..100 {
            b.after_exit(s(0));
        }
        assert_eq!(b.after_exit(s(0)), s(60));
    }

    #[tokio::test]
    async fn stop_escalates_to_kill() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("stubborn.sh");
        let ready = d.path().join("ready");
        std::fs::write(
            &exe,
            format!(
                "#!/bin/sh\ntrap '' TERM\ntouch '{}'\nwhile :; do sleep 0.05; done\n",
                ready.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let spec = Spec {
            exe,
            occupied: false,
            data_root: d.path().into(),
            log_dir: d.path().join("logs"),
            marker_dir: None,
            sec_dir: d.path().join("sec"),
        };
        let c = Child::start(&spec, Arc::new(Notify::new())).unwrap();
        let pid = c.pid();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready.exists() {
            assert!(Instant::now() < deadline, "script never set its trap");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let t = Instant::now();
        let how = c.stop(Duration::from_millis(200)).await;
        assert!(t.elapsed() >= Duration::from_millis(200), "{how}");
        assert!(how.contains("signal"), "{how}");
        // SAFETY: signal 0 only checks for existence.
        assert_ne!(unsafe { libc::kill(pid, 0) }, 0);
    }

    #[tokio::test]
    async fn dropped_handle_kills_and_reaps() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("sleepy.sh");
        std::fs::write(&exe, "#!/bin/sh\nexec sleep 3600\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let spec = Spec {
            exe,
            occupied: false,
            data_root: d.path().into(),
            log_dir: d.path().join("logs"),
            marker_dir: None,
            sec_dir: d.path().join("sec"),
        };
        let exited = Arc::new(Notify::new());
        let c = Child::start(&spec, exited.clone()).unwrap();
        let pid = c.pid();
        drop(c);
        tokio::time::timeout(Duration::from_secs(5), exited.notified())
            .await
            .expect("dropped child never reaped");
        // SAFETY: signal 0 only checks for existence.
        assert_ne!(unsafe { libc::kill(pid, 0) }, 0);
    }
}
