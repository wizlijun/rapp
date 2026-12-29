//! A service with the real `rapp-term` on a data root of its own. No Terminal.app: a launcher of the test's own runs each
//! window's file in a pty.

use super::{bins, term_bin, PASSWORD, TEST_PORTS};
use rapp_service::{HostOpts, Service};
use rapp_update::fake::FakeRunner;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

/// The device's id, unless its test gives another.
pub const ID: &str = "123456789";
/// Shells start slowly on a busy machine.
pub const LONG: Duration = Duration::from_secs(30);

/// The data root, a short directory (for the terminals' sockets), and the programs. Dropped, it ends every window, terminal
/// and program started in it: drop the service first.
pub struct Windows {
    pub id: String,
    pub root: PathBuf,
    bins: TempDir,
    _dir: TempDir,
}

/// The window, in `launch.sh`: `sh <its file>` (`$2`) in a pty of its own, with this system's `script`, in the
/// background, as one process group whose number goes in `<at>/groups`, to be ended. `script` gives up its window when
/// its input ends, so the input is held open.
///
/// macOS: `/bin/sh` is bash, whose `set -m` makes the job a group of its own also with no tty; BSD's `script` takes the
/// command after the typescript file.
#[cfg(target_os = "macos")]
fn window(at: &str) -> String {
    format!("set -m\n{{ sleep 600 | script -q /dev/null sh \"$2\"; }} >/dev/null 2>&1 &\necho $! >> '{at}/groups'\n")
}

/// Linux: `/bin/sh` is often dash, whose `set -m` with no tty (as here) only says "job control turned off": the job
/// would stay in the launcher's group and `$!` name no group. So `setsid` makes it a session (and group) of its own,
/// which writes its number itself. util-linux's `script` takes the command as one `-c` string, run by `$SHELL`; `exec`
/// leaves the window's program as `script`'s child, which it passes a SIGTERM to.
#[cfg(target_os = "linux")]
fn window(at: &str) -> String {
    format!(
        "setsid sh -c 'echo $$ >> \"$1\"; sleep 600 | script -q -e -c \"exec sh \\\"$2\\\"\" /dev/null' \
         window '{at}/groups' \"$2\" >/dev/null 2>&1 &\n"
    )
}

/// What runs a window: `launch.sh` in the data root `at`, run as `launch.sh <app> <file>`. It notes each launch in
/// `launches` (`RAPP_LAUNCH_BACKGROUND`), opens none while `no-window` is there, and runs the file in a shell of a home
/// of its own.
pub fn launch_sh(at: &str) -> String {
    format!(
        "#!/bin/sh\necho \"${{RAPP_LAUNCH_BACKGROUND:-0}}\" >> '{at}/launches'\n[ -e '{at}/no-window' ] && exit 0\n\
         unset ZDOTDIR RAPP_ZDOTDIR TERM_PROGRAM\nexport HOME='{at}/home'\n{}",
        window(at)
    )
}

pub fn script(path: &Path, body: &str) {
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
}

impl Windows {
    pub fn new() -> Windows {
        Windows::of(ID, &json!({"key": rapp_wire::Key::new_local().to_string()}))
    }

    /// Those of the device `id`, with `more` in its `service.json`: `key`, to trust and be trusted by the devices holding it,
    /// and `relay`.
    pub fn of(id: &str, more: &Value) -> Windows {
        let dir = tempfile::Builder::new().prefix("rh").tempdir_in("/tmp").unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (home, bins, at) = (root.join("l"), bins(), root.display());
        for d in [&home, &root.join("home")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let mut cfg = json!({"id": id, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0});
        cfg.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
        std::fs::write(home.join("term.json"), r#"{"allow":true}"#).unwrap();
        // A shell that ends after its test writes nothing.
        for f in [".zshrc", ".bash_profile"] {
            std::fs::write(root.join("home").join(f), "PS1='$ '\nHISTFILE=\n").unwrap();
        }
        script(&root.join("launch.sh"), &launch_sh(&at.to_string()));
        let term = bins.path().join("rapp-term");
        std::fs::remove_file(&term).unwrap();
        script(
            &term,
            &format!(
                "#!/bin/sh\n[ \"$1\" = serve ] && [ -e '{at}/serve.sh' ] && exec '{at}/serve.sh'\n\
                 [ \"$1\" = serve ] && [ -e '{at}/gated' ] && exec '{bin}' \"$@\" --launch-with '{at}/launch.sh' --data-root '{at}/gate-root'\n\
                 [ \"$1\" = serve ] && exec '{bin}' \"$@\" --launch-with '{at}/launch.sh' --no-gates\nexec '{bin}' \"$@\"\n",
                bin = term_bin().display()
            ),
        );
        Windows { id: id.into(), root, bins, _dir: dir }
    }

    pub async fn service(&self, host: Option<HostOpts>) -> Service {
        self.service_with(host, None).await
    }

    /// [`Windows::service`] with the app lock's places (`Opts::applock`): the public mark is looked at there.
    pub async fn service_with(&self, host: Option<HostOpts>, applock: Option<rapp_applock::wipe::Places>) -> Service {
        self.service_full(host, applock, Arc::new(FakeRunner::new()), None).await
    }

    /// [`Windows::service_with`] with the updater's programs and timings.
    pub async fn service_full(
        &self,
        host: Option<HostOpts>,
        applock: Option<rapp_applock::wipe::Places>,
        runner: Arc<dyn rapp_service::Runner>,
        update: Option<rapp_service::UpdateOpts>,
    ) -> Service {
        let home = self.home();
        Service::start(rapp_service::Opts {
            home: home.clone(),
            bin_dir: Some(self.bins.path().to_path_buf()),
            gui: None,
            lock_grace: Duration::from_secs(1),
            worker_idle: Duration::from_secs(60),
            log_dir: home.join("logs"),
            runner,
            update,
            data_root: Some(self.root.clone()),
            // Through a relay, other devices get no address of this machine.
            advertise_lan: Some(vec![]),
            forward_sum_every: Duration::from_secs(600),
            forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
            channels: true,
            pacing: true,
            map_ports: TEST_PORTS,
            own_ports: true,
            load: None,
            ai_usage: None,
            host,
            resident: None,
            prelogin: false,
            applock,
        })
        .await
        .unwrap()
    }

    /// Where its programs are: `rapp-host` keeps what it was asked there, and is told there what to say.
    pub fn bins(&self) -> &Path {
        self.bins.path()
    }

    /// The service's `local/`.
    pub fn home(&self) -> PathBuf {
        self.root.join("l")
    }

    /// The lines of `<root>/<file>`. `launches` has one for each window: `1` when its app was to stay where it is.
    /// What a test's program writes to `pids` is ended with the rest.
    pub fn lines(&self, file: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.root.join(file)).unwrap_or_default();
        text.lines().map(String::from).collect()
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        // SIGTERM first, so that a terminal ends its program.
        for (signal, rounds) in [("-TERM", 30), ("-KILL", 30)] {
            for _ in 0..rounds {
                let mut all = self.lines("pids");
                all.extend(self.lines("groups").iter().map(|g| format!("-{g}")));
                let sockets = std::fs::read_dir(self.home().join("term/pty")).into_iter().flatten().flatten();
                all.extend(sockets.filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".sock")?.to_string())));
                // Every one of them, also once one was still there.
                if all.iter().filter(|p| kill(signal, p)).count() == 0 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        eprintln!("some of the test's programs did not end: {}", self.root.display());
    }
}

/// Whether there was such a process (or, `-<pid>`, group).
pub fn kill(signal: &str, pid: &str) -> bool {
    let mut c = Command::new("/bin/kill");
    c.args([signal, "--", pid]).stdout(Stdio::null()).stderr(Stdio::null());
    c.status().is_ok_and(|s| s.success())
}
