//! Programs that stand in for claude, codex and the like in tests: none of the real ones, nor their files, is touched.

use std::path::{Path, PathBuf};

/// Writes the program `name` into `dir`, an `sh` script: it writes its arguments as the first line of `log` and says it is
/// `idle` (OSC 7501); then for each line it reads it adds that to `log`, says it is `working`, prints `got: <the line>` and
/// says it is `done`. Gives its path.
#[allow(dead_code)]
pub fn fake_bin(dir: &Path, name: &str, log: &Path) -> PathBuf {
    fake(dir, name, log, "")
}

/// [`fake_bin`] that runs `waits` (lines of `sh`; the line it read is `$line`) each time before it says it stopped.
#[allow(dead_code)]
pub fn fake_bin_waits(dir: &Path, name: &str, log: &Path, waits: &str) -> PathBuf {
    fake(dir, name, log, waits)
}

/// [`fake_bin`] for `claude` that also draws Claude Code's input box with nothing in it before it says it stopped: only then is
/// it tagged when it is put away.
#[allow(dead_code)]
pub fn fake_claude(dir: &Path, log: &Path) -> PathBuf {
    let rule = "─".repeat(30);
    fake(dir, "claude", log, &format!("printf '\\033[2J\\033[H%s\\r\\n❯ \\r\\n%s\\033[2;3H' '{rule}' '{rule}'\n"))
}

/// [`fake_bin`], which runs `waits` (lines of `sh`) each time before it says it stopped.
fn fake(dir: &Path, name: &str, log: &Path, waits: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let log = log.display().to_string().replace('\'', r"'\''");
    let script = format!(
        "#!/bin/sh\n\
         is() {{ printf '\\033]7501;state=%s\\007' \"$1\"; }}\n\
         printf '%s\\n' \"$*\" >'{log}'\n\
         {waits}\
         is idle\n\
         while IFS= read -r line; do\n\
         \x20 printf '%s\\n' \"$line\" >>'{log}'\n\
         \x20 is working\n\
         \x20 printf 'got: %s\\n' \"$line\"\n\
         {waits}\
         \x20 is done\n\
         done\n"
    );
    let path = dir.join(name);
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}
