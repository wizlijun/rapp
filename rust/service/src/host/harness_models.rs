//! The models a Host's AI tool offers itself, for the 模型 tab's choosers (SF-261214-02): a tool that runs more than one
//! maker's models (opencode, agy) has a list of its own, and the owner picks from that rather than from the whole
//! table. Read by running the tool (`opencode models`, `agy models`), kept a while: agy asks its server and takes
//! seconds. Nothing read (an older tool, no network, a tool that is not one of these): no list, and the app uses its
//! own table as before.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The tools with a list of their own.
pub const PROGS: [&str; 2] = ["opencode", "agy"];

/// How long a list is taken as it is.
const FRESH: Duration = Duration::from_secs(30 * 60);

/// How long the tool may take to say its list.
const RUN_MAX: Duration = Duration::from_secs(60);

/// How long `host_get` waits for a list not read yet; a slower one is there the next time.
pub const WAIT: Duration = Duration::from_secs(3);

/// At most this many models are kept: a tool's list is a page, not a catalogue.
const MAX: usize = 400;

/// One model the tool lists: its id as the tool takes it (`opencode/claude-opus-5-5`, `gemini-4-neon-high`), and the
/// name it shows, where it shows one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: Option<String>,
}

/// Strips ANSI terminal escape sequences (`\x1b[...X`), in case a CLI prints colour or cursor control on stdout.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            if it.peek() == Some(&'[') {
                it.next();
                for ch in it.by_ref() {
                    if ('@'..='~').contains(&ch) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The models in a tool's output: a line whose first field (up to a tab or a two-space column gap, else the whole
/// line) is a model id; spinner frames separated by `\r` (「⠋ Fetching available models...」) and prose errors are left
/// out, and so is an id seen before.
pub fn parse(text: &str) -> Vec<Model> {
    let clean = strip_ansi(text);
    let mut out: Vec<Model> = Vec::new();
    for raw in clean.split(['\r', '\n']) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (id, name) = match line.split_once('\t').or_else(|| line.split_once("  ")) {
            Some((a, b)) => (a.trim(), Some(b.trim()).filter(|b| !b.is_empty())),
            None => (line, None),
        };
        let ok = !id.is_empty()
            && id.len() <= 120
            && id.bytes().any(|b| b.is_ascii_alphabetic())
            && !id.ends_with(':')
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:/-".contains(&b));
        if ok && out.len() < MAX && !out.iter().any(|m| m.id == id) {
            out.push(Model { id: id.to_string(), name: name.map(str::to_string) });
        }
    }
    out
}

/// What `host_get` says of `models`, under `model_list`.
pub fn json(prog: &str, models: &[Model]) -> Value {
    let list: Vec<Value> = models.iter().map(|m| json!({"id": m.id, "name": m.name})).collect();
    json!({"prog": prog, "models": list})
}

/// `exe models`, within [`RUN_MAX`]; none when it fails, says nothing or takes longer.
fn run(exe: &Path) -> Option<Vec<Model>> {
    let mut child = Command::new(exe).arg("models").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.by_ref().take(1 << 20).read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if start.elapsed() < RUN_MAX => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let text = reader.join().ok()?;
    let models = parse(&text);
    (status?.success() && !models.is_empty()).then_some(models)
}

#[derive(Default)]
struct Slot {
    /// When the last read ended.
    at: Option<Instant>,
    list: Option<Vec<Model>>,
    reading: bool,
}

type Cache = (Mutex<HashMap<PathBuf, Slot>>, Condvar);

fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(|| (Mutex::new(HashMap::new()), Condvar::new()))
}

/// The list of the tool at `exe`: the one kept while it is fresh; else read again (once at a time), waiting `wait` for
/// it, and the one kept before when it does not come in time or the read fails.
pub fn list(exe: &Path, wait: Duration) -> Option<Vec<Model>> {
    list_with(exe, wait, run)
}

fn list_with(exe: &Path, wait: Duration, read: fn(&Path) -> Option<Vec<Model>>) -> Option<Vec<Model>> {
    let (lock, cv) = cache();
    let mut map = lock.lock().unwrap_or_else(|e| e.into_inner());
    let slot = map.entry(exe.to_path_buf()).or_default();
    if slot.list.is_some() && slot.at.is_some_and(|at| at.elapsed() < FRESH) {
        return slot.list.clone();
    }
    // A failed read is not tried again at once either.
    let tried = slot.at.is_some_and(|at| at.elapsed() < FRESH);
    if !slot.reading && !tried {
        slot.reading = true;
        let exe = exe.to_path_buf();
        let spawned = std::thread::Builder::new().name("host-models".into()).spawn(move || {
            let got = read(&exe);
            let (lock, cv) = cache();
            let mut map = lock.lock().unwrap_or_else(|e| e.into_inner());
            let slot = map.entry(exe).or_default();
            slot.reading = false;
            slot.at = Some(Instant::now());
            if got.is_some() {
                slot.list = got;
            }
            cv.notify_all();
        });
        if spawned.is_err() {
            slot.reading = false;
        }
    }
    let deadline = Instant::now() + wait;
    loop {
        let reading = map.get(exe).is_some_and(|s| s.reading);
        let left = deadline.saturating_duration_since(Instant::now());
        if !reading || left.is_zero() {
            break;
        }
        map = cv.wait_timeout(map, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    map.get(exe).and_then(|s| s.list.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_opencode_and_agy_lists() {
        let oc = parse("ones/deepseek-v4.1-flash\nopencode/claude-opus-5-5\nopencode/gpt-6.2-sol\n\nopencode/claude-opus-5-5\n");
        assert_eq!(oc.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["ones/deepseek-v4.1-flash", "opencode/claude-opus-5-5", "opencode/gpt-6.2-sol"]);
        assert!(oc.iter().all(|m| m.name.is_none()));
        let agy = parse("Fetching available models...\ngemini-4-neon-high\tGemini 4 Neon (High)\nclaude-opus-5-5-low\tClaude Opus 5.5 (Low)\n");
        assert_eq!(
            agy,
            [
                Model { id: "gemini-4-neon-high".into(), name: Some("Gemini 4 Neon (High)".into()) },
                Model { id: "claude-opus-5-5-low".into(), name: Some("Claude Opus 5.5 (Low)".into()) },
            ]
        );
        assert_eq!(json("agy", &agy[..1]), json!({"prog": "agy", "models": [{"id": "gemini-4-neon-high", "name": "Gemini 4 Neon (High)"}]}));
        // Real agy 1.6.0 stdout: `\r`-separated braille spinner frames followed by space-aligned columns and `\r\n`.
        let real_agy = "\r⠋ Fetching available models...\r⠙ Fetching available models...\rgemini-4-neon-high            Gemini 4 Neon (High)\r\ngemini-4-carbon-high          Gemini 4 Carbon (High)\r\ngemini-4-hydrogen-low         Gemini 4 Hydrogen (Low)\r\ngemini-pro-orchestrator-neon  Orchestrator (Neon)\r\ngemini-pro-orchestrator       Orchestrator (Carbon)\r\nclaude-opus-5-5-high          Claude Opus 5.5 (High)\r\n";
        let got = parse(real_agy);
        assert_eq!(
            got,
            [
                Model { id: "gemini-4-neon-high".into(), name: Some("Gemini 4 Neon (High)".into()) },
                Model { id: "gemini-4-carbon-high".into(), name: Some("Gemini 4 Carbon (High)".into()) },
                Model { id: "gemini-4-hydrogen-low".into(), name: Some("Gemini 4 Hydrogen (Low)".into()) },
                Model { id: "gemini-pro-orchestrator-neon".into(), name: Some("Orchestrator (Neon)".into()) },
                Model { id: "gemini-pro-orchestrator".into(), name: Some("Orchestrator (Carbon)".into()) },
                Model { id: "claude-opus-5-5-high".into(), name: Some("Claude Opus 5.5 (High)".into()) },
            ]
        );
        // An error said on stdout, or a bare version number, is no list.
        assert!(parse("Error: not logged in\n").is_empty());
        assert!(parse("Error:  not logged in\n1.6.0\n").is_empty());
    }

    fn quick(_: &Path) -> Option<Vec<Model>> {
        Some(vec![Model { id: "opencode/x".into(), name: None }])
    }

    fn slow(_: &Path) -> Option<Vec<Model>> {
        std::thread::sleep(Duration::from_millis(400));
        Some(vec![Model { id: "agy-y".into(), name: None }])
    }

    fn fails(_: &Path) -> Option<Vec<Model>> {
        None
    }

    #[test]
    fn a_list_is_kept_and_a_slow_one_comes_the_next_time() {
        let a = Path::new("/nowhere/quick-tool");
        assert_eq!(list_with(a, WAIT, quick).unwrap()[0].id, "opencode/x");
        // Kept: a failing reader is not asked.
        assert_eq!(list_with(a, WAIT, fails).unwrap()[0].id, "opencode/x");
        let b = Path::new("/nowhere/slow-tool");
        assert!(list_with(b, Duration::from_millis(20), slow).is_none());
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(list_with(b, Duration::ZERO, fails).unwrap()[0].id, "agy-y");
        let c = Path::new("/nowhere/failing-tool");
        assert!(list_with(c, WAIT, fails).is_none());
        // Not tried again at once.
        assert!(list_with(c, WAIT, quick).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn runs_the_tool() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("opencode");
        std::fs::write(&exe, "#!/bin/sh\n[ \"$1\" = models ] || exit 2\necho opencode/claude-opus-5-5\necho ones/deepseek-v4.1-flash\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(run(&exe).unwrap().len(), 2);
        let bad = d.path().join("agy");
        std::fs::write(&bad, "#!/bin/sh\necho gemini-4-neon-high\nexit 1\n").unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(run(&bad).is_none());
    }
}
