//! Programs that stand in for claude, codex and the like in tests: none of the real ones, nor their files, is touched.

use std::path::{Path, PathBuf};

/// Writes the program `name` into `dir`, an `sh` script: it writes its arguments as the first line of `log` and says it is
/// `idle` (OSC 7501); then for each line it reads it adds that to `log`, says it is `working`, prints `got: <the line>` and
/// says it is `done`. Gives its path.
pub fn fake_bin(dir: &Path, name: &str, log: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let log = log.display().to_string().replace('\'', r"'\''");
    let script = format!(
        "#!/bin/sh\n\
         is() {{ printf '\\033]7501;state=%s\\007' \"$1\"; }}\n\
         printf '%s\\n' \"$*\" >'{log}'\n\
         is idle\n\
         while IFS= read -r line; do\n\
         \x20 printf '%s\\n' \"$line\" >>'{log}'\n\
         \x20 is working\n\
         \x20 printf 'got: %s\\n' \"$line\"\n\
         \x20 is done\n\
         done\n"
    );
    let path = dir.join(name);
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}
