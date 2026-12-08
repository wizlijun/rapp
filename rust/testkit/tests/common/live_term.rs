//! A live terminal: the real `rapp-term` as the service's worker, and a session running in it.

use super::*;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

/// The real `rapp-term` next to the test binary (`target/debug/deps/<test>-x` -> `target/debug/rapp-term`),
/// built first if it is not there (`cargo test -p rapp-testkit` alone does not build it).
pub fn real_term() -> PathBuf {
    if let Some(p) = std::env::var_os("RAPP_REAL_TERM") {
        return PathBuf::from(p);
    }
    let exe = std::env::current_exe().unwrap();
    let bin = exe.parent().unwrap().parent().unwrap().join("rapp-term");
    if !bin.exists() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-p", "rapp-term"]).status().unwrap().success();
        assert!(ok && bin.exists(), "cannot build rapp-term");
    }
    bin
}

/// `bins()`, with the real `rapp-term`.
pub fn bins_real() -> tempfile::TempDir {
    let d = bins();
    std::fs::remove_file(d.path().join("rapp-term")).unwrap();
    std::os::unix::fs::symlink(real_term(), d.path().join("rapp-term")).unwrap();
    d
}

/// A `rapp-term run` in a pty of its own, running a program that logs each line it reads. Its window output goes
/// to `out`.
pub struct Win {
    child: Child,
    out: PathBuf,
    got: PathBuf,
}

impl Win {
    /// In the sessions of `pty_dir`, named `name`; its files go to `scratch`.
    pub fn start(pty_dir: &Path, scratch: &Path, name: &str) -> Win {
        let prog = format!(
            "import sys\nf=open({:?},'a')\nfor l in iter(sys.stdin.readline,''):\n  f.write(l.strip()+'\\n'); f.flush()\n",
            scratch.join("got.log").to_str().unwrap()
        );
        Win::run(pty_dir, scratch, name, &["/usr/bin/python3", "-u", "-c", &prog])
    }

    /// The same with the program `cmd`, which logs nothing.
    pub fn run(pty_dir: &Path, scratch: &Path, name: &str, cmd: &[&str]) -> Win {
        let (out, got) = (scratch.join("window.out"), scratch.join("got.log"));
        let child = Command::new("/usr/bin/python3")
            .args(["-c", "import pty,sys; pty.spawn(sys.argv[1:])"])
            .arg(real_term())
            .args(["run", "--dir"])
            .arg(pty_dir)
            .args(["--name", name, "--"])
            .args(cmd)
            .stdin(Stdio::piped())
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Win { child, out, got }
    }

    pub fn output(&self) -> String {
        String::from_utf8_lossy(&std::fs::read(&self.out).unwrap_or_default()).into_owned()
    }

    pub fn lines(&self) -> Vec<String> {
        std::fs::read_to_string(&self.got).unwrap_or_default().lines().map(String::from).collect()
    }

    pub async fn wait_lines(&self, n: usize) -> Vec<String> {
        let end = Instant::now() + WAIT;
        loop {
            let l = self.lines();
            if l.len() >= n {
                return l;
            }
            assert!(Instant::now() < end, "program got {l:?}, wanted {n} lines");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Drop for Win {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
