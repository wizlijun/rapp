//! Programs that stand in for claude, codex and the like in tests: none of the real ones, nor their files, is touched.

use std::path::{Path, PathBuf};

/// Writes the program `name` into `dir`, an `sh` script: it writes its arguments as the first line of `log` and says it is
/// `idle` (OSC 7501); then for each line it reads it adds that to `log`, says it is `working`, prints `got: <the line>` and
/// says it is `done`. A line `/rename <name>` it shows it took, as claude and codex do: `renamed to <name>`. Gives its path.
#[allow(dead_code)]
pub fn fake_bin(dir: &Path, name: &str, log: &Path) -> PathBuf {
    fake(dir, name, log, "", true)
}

/// [`fake_bin`] that runs `waits` (lines of `sh`; the line it read is `$line`) each time before it says it stopped.
#[allow(dead_code)]
pub fn fake_bin_waits(dir: &Path, name: &str, log: &Path, waits: &str) -> PathBuf {
    fake(dir, name, log, waits, true)
}

/// [`fake_bin`] that does not show it took a `/rename`: nothing tells that the name is there.
#[allow(dead_code)]
pub fn fake_bin_unrenamed(dir: &Path, name: &str, log: &Path) -> PathBuf {
    fake(dir, name, log, "", false)
}

/// A `codex` that reads key by key, as the real one does, and is told a paste by brackets (it asks for them) or by keys that
/// come in one piece: whatever comes with an Enter in one read is a paste, its Enter a new line in the box, and nothing is sent.
/// Only an Enter that comes alone sends what is in the box. Else as [`fake_bin`]: its arguments, then what it was sent, in
/// `log`; `idle`, `working` and `done`; `renamed to <name>` for `/rename <name>`.
#[allow(dead_code)]
pub fn fake_codex_keys(dir: &Path, log: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let log = log.display().to_string().replace('\'', r"'\''");
    let script = format!(
        "#!/bin/sh\n\
         is() {{ printf '\\033]7501;state=%s\\007' \"$1\"; }}\n\
         printf '%s\\n' \"$*\" >'{log}'\n\
         stty raw -echo\n\
         printf '\\033[?2004h'\n\
         e=$(printf '\\033'); r=$(printf '\\r')\n\
         buf=\n\
         is idle\n\
         while :; do\n\
         \x20 c=$(dd bs=4096 count=1 2>/dev/null; echo .); c=${{c%.}}\n\
         \x20 [ -n \"$c\" ] || exit 0\n\
         \x20 if [ \"$c\" = \"$r\" ]; then\n\
         \x20   line=$buf; buf=\n\
         \x20   printf '%s\\n' \"$line\" >>'{log}'\n\
         \x20   is working\n\
         \x20   printf '\\r\\ngot: %s\\r\\n' \"$line\"\n\
         \x20   case \"$line\" in \"/rename \"*) printf 'renamed to %s\\r\\n' \"${{line#/rename }}\";; esac\n\
         \x20   is done\n\
         \x20 else\n\
         \x20   c=$(printf '%s' \"$c\" | sed \"s/$e\\[20[01]~//g\" | tr '\\r' '\\n'; echo .); c=${{c%.}}\n\
         \x20   buf=\"$buf$c\"\n\
         \x20   printf '\\r\\033[K> %s' \"$(printf '%s' \"$buf\" | tr '\\n' ' ')\"\n\
         \x20 fi\n\
         done\n"
    );
    let path = dir.join("codex");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// [`fake_bin`] for `claude` that also draws Claude Code's input box with nothing in it before it says it stopped: only then is
/// it tagged when it is put away.
#[allow(dead_code)]
pub fn fake_claude(dir: &Path, log: &Path) -> PathBuf {
    let rule = "─".repeat(30);
    fake(dir, "claude", log, &format!("printf '\\033[2J\\033[H%s\\r\\n❯ \\r\\n%s\\033[2;3H' '{rule}' '{rule}'\n"), true)
}

/// [`fake_bin`], which runs `waits` (lines of `sh`) each time before it says it stopped; with `renamed`, it shows a name it took.
fn fake(dir: &Path, name: &str, log: &Path, waits: &str, renamed: bool) -> PathBuf {
    let renamed = if renamed { "\x20 case \"$line\" in \"/rename \"*) printf 'renamed to %s\\n' \"${line#/rename }\";; esac\n" } else { "" };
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
         {renamed}\
         \x20 is done\n\
         done\n"
    );
    let path = dir.join(name);
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}
