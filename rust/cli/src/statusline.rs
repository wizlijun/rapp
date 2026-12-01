//! `rapp statusline [--agy]` (AI usage spec §7.2, §7.4): the status-bar command Claude Code (or agy) runs once
//! linked. It records the quota the CLI hands over on stdin to `~/.config/rapp/statusline/<claude|agy>.json`, where the
//! AI usage component reads it, then passes stdin unchanged to the user's own status-bar command (kept beside it in
//! `<claude|agy>.orig.json` when linking) and prints what that prints. The user's command gets 1 s; past that this
//! status line is given up, so the CLI never waits on it. Without one, an empty line.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(1);

fn dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".config").join("rapp").join("statusline"))
}

/// What is kept of the input: the quota, the model and the time (agy's whole input, whose field names vary).
pub fn record(input: &Value, agy: bool, now: u64) -> Value {
    let mut r = json!({"at": now, "rate_limits": input["rate_limits"], "model": input["model"]});
    if agy {
        r["data"] = input.clone();
    }
    r
}

fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)
}

/// Runs `cmd` through the shell with `input` on its stdin; its stdout if it finished within `wait`.
pub fn pass_on(cmd: &str, input: &[u8], wait: Duration) -> Option<Vec<u8>> {
    let mut child = if cfg!(windows) {
        Command::new("cmd").args(["/C", cmd]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?
    } else {
        Command::new("sh").args(["-c", cmd]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?
    };
    let mut stdin = child.stdin.take()?;
    let data = input.to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let start = Instant::now();
    let out = rx.recv_timeout(wait).ok();
    if out.is_none() || start.elapsed() >= wait {
        let _ = child.kill();
    }
    let _ = child.wait();
    out
}

pub fn run(agy: bool) {
    let mut input = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut input);
    let parsed: Value = serde_json::from_slice(&input).unwrap_or_default();
    let name = if agy { "agy" } else { "claude" };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dir = dir();
    if let Some(d) = &dir {
        if parsed.is_object() {
            let _ = write_atomic(&d.join(format!("{name}.json")), record(&parsed, agy, now).to_string().as_bytes());
        }
    }
    let orig = dir
        .and_then(|d| std::fs::read(d.join(format!("{name}.orig.json"))).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["command"].as_str().map(String::from))
        .filter(|c| !c.trim().is_empty());
    let shown = orig.and_then(|c| pass_on(&c, &input, WAIT));
    let mut out = std::io::stdout();
    match shown {
        Some(s) => {
            let _ = out.write_all(&s);
        }
        None => {
            let _ = out.write_all(b"\n");
        }
    }
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_quota_and_the_model() {
        let input = json!({"rate_limits":{"five_hour":{"used_percentage":62.0,"resets_at":9}},"model":{"id":"opus"},"transcript_path":"/x"});
        let r = record(&input, false, 5);
        assert_eq!(r, json!({"at":5,"rate_limits":input["rate_limits"],"model":{"id":"opus"}}));
        assert_eq!(record(&input, true, 5)["data"]["transcript_path"], "/x");
    }

    #[cfg(unix)]
    #[test]
    fn passes_stdin_on_and_gives_up_after_the_wait() {
        let out = pass_on("tr a-z A-Z", b"hello", Duration::from_secs(5)).unwrap();
        assert_eq!(out, b"HELLO");
        let t = Instant::now();
        assert!(pass_on("sleep 5", b"", Duration::from_millis(200)).is_none());
        assert!(t.elapsed() < Duration::from_secs(3));
    }
}
