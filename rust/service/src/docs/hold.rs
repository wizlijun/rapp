//! Someone is changing a paragraph or a section on a phone (step 3 spec §6.3): the phone says so, again every 10 seconds,
//! and after 30 seconds without that it is let go. Only kept in memory. A command whose change would change what is held
//! waits for the person to let go, 30 seconds at most, and holds no lock meanwhile; nobody else waits.

use super::watch::Shared;
use super::Docs;
use rapp_docs::marks;
use rapp_net::msg::DocPart;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long one is held without being said again.
pub const FOR: Duration = Duration::from_secs(30);
/// How long a command waits at most.
pub const WAIT: Duration = Duration::from_secs(30);
/// The most one device holds of a document at once, and the most of one document.
const PER_DEVICE: usize = 4;
const PER_DOC: usize = 16;
/// How often a command that waits looks again.
const LOOK: Duration = Duration::from_millis(200);

/// What is held, by document.
#[derive(Default)]
pub(super) struct Holds {
    all: Mutex<HashMap<PathBuf, Vec<Held>>>,
    /// [WAIT]; a test has a shorter one.
    pub wait: Mutex<Option<Duration>>,
}

#[derive(Clone, Debug)]
struct Held {
    device: String,
    heading: String,
    /// Without the marks.
    old: String,
    until: Instant,
    /// The same, as the time of day (Unix milliseconds), for the phones.
    until_ms: u64,
}

impl Shared {
    /// `doc_hold`: `device` holds `part` of the document at `real`, or with `off` lets it go. Whether that changed what
    /// is told.
    pub(super) fn hold_part(&self, real: &Path, device: &str, part: &DocPart, off: bool) -> bool {
        self.hold_at(real, device, part, off, Instant::now())
    }

    pub(super) fn hold_at(&self, real: &Path, device: &str, part: &DocPart, off: bool, now: Instant) -> bool {
        let old = marks::plain(&part.old).text.trim_matches('\n').to_string();
        let mut all = self.holds.all.lock().unwrap();
        let list = all.entry(real.into()).or_default();
        let before = list.len();
        list.retain(|h| h.until > now);
        let mut told = list.len() != before;
        let at = list.iter().position(|h| h.device == device && h.old == old);
        match (at, off) {
            (Some(i), true) => {
                list.remove(i);
                told = true;
            }
            (Some(i), false) => {
                list[i].until = now + FOR;
                list[i].until_ms = until_ms(FOR);
            }
            (None, true) => {}
            // More are not kept, and nobody is told.
            (None, false) if old.trim().is_empty() || list.len() >= PER_DOC || list.iter().filter(|h| h.device == device).count() >= PER_DEVICE => {}
            (None, false) => {
                list.push(Held { device: device.into(), heading: part.heading.clone(), old, until: now + FOR, until_ms: until_ms(FOR) });
                told = true;
            }
        }
        if list.is_empty() {
            all.remove(real);
        }
        told
    }

    /// Those that hold a part of the document at `real` that is in it now: `[{"heading","by","until"}]`.
    pub(super) fn held(&self, real: &Path) -> Vec<Value> {
        let now = std::fs::read(real).ok().map(|b| marks::plain(&super::put::bare(&String::from_utf8_lossy(&b))).text).unwrap_or_default();
        self.holding(real, Instant::now())
            .into_iter()
            .filter(|h| has(&now, &h.old))
            .map(|h| json!({"heading": h.heading, "by": h.device, "until": h.until_ms}))
            .collect()
    }

    fn holding(&self, real: &Path, now: Instant) -> Vec<Held> {
        let all = self.holds.all.lock().unwrap();
        all.get(real).into_iter().flatten().filter(|h| h.until > now).cloned().collect()
    }

    /// Whether what is held of the document is in `now` and is not, as it was, in `new`.
    pub(super) fn would_change_held(&self, real: &Path, now: &str, new: &str) -> bool {
        let (now, new) = (marks::plain(&super::put::bare(now)).text, marks::plain(&super::put::bare(new)).text);
        self.holding(real, Instant::now()).iter().any(|h| has(&now, &h.old) && !has(&new, &h.old))
    }

    fn wait_most(&self) -> Duration {
        self.holds.wait.lock().unwrap().unwrap_or(WAIT)
    }
}

impl Docs {
    /// Waits while what a command makes of the document at `real` (`make` of what it is now; None: nothing) would change
    /// what somebody holds: until they let go, or [WAIT]. How long it waited; zero: not at all. Blocks, and holds no lock.
    pub(super) fn wait_held(&self, real: &Path, make: impl Fn(&str) -> Option<String>) -> Duration {
        let (s, begun) = (&self.shared, Instant::now());
        let most = s.wait_most();
        let mut waited = false;
        let done = |waited: bool| if waited { begun.elapsed().max(Duration::from_millis(1)) } else { Duration::ZERO };
        loop {
            if s.holding(real, Instant::now()).is_empty() {
                return done(waited);
            }
            let Some(now) = std::fs::read(real).ok().and_then(|b| String::from_utf8(b).ok()) else { return done(waited) };
            if !make(&now).is_some_and(|new| s.would_change_held(real, &now, &new)) {
                return done(waited);
            }
            waited = true;
            if begun.elapsed() >= most {
                return done(waited);
            }
            std::thread::sleep(LOOK.min(most.saturating_sub(begun.elapsed())));
        }
    }
}

/// Whether `part` is in `text` as it is: whole lines.
fn has(text: &str, part: &str) -> bool {
    let part = part.trim_matches('\n');
    !part.is_empty()
        && text.match_indices(part).any(|(at, _)| (at == 0 || text[..at].ends_with('\n')) && (at + part.len() == text.len() || text[at + part.len()..].starts_with('\n')))
}

fn until_ms(d: Duration) -> u64 {
    crate::res::local::now_ms() + d.as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::super::write::tests::ready;
    use super::*;
    use std::fs;

    const DOC: &str = "# T\n\n## One\n\nfirst words\n\n## Two\n\nsecond words\n";

    fn rig() -> (Docs, PathBuf, [tempfile::TempDir; 2]) {
        let (home, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let real = fs::canonicalize(files.path()).unwrap().join("a.md");
        fs::write(&real, DOC).unwrap();
        let docs = Docs::new(home.path());
        ready(&docs);
        (docs, real, [home, files])
    }

    fn part(old: &str) -> DocPart {
        DocPart { heading: "One".into(), old: old.into() }
    }

    #[test]
    fn held_until_let_go_or_thirty_seconds() {
        let (d, real, _dirs) = rig();
        let s = &d.shared;
        let t = Instant::now();
        assert!(s.hold_at(&real, "iPhone", &part("first words"), false, t));
        let h = s.held(&real);
        assert_eq!((h.len(), &h[0]["heading"], &h[0]["by"]), (1, &json!("One"), &json!("iPhone")));
        // Said again: one, held longer.
        assert!(!s.hold_at(&real, "iPhone", &part("first words"), false, t + Duration::from_secs(20)));
        assert_eq!(s.holding(&real, t + Duration::from_secs(45)).len(), 1);
        assert!(s.holding(&real, t + Duration::from_secs(51)).is_empty());
        assert!(s.hold_at(&real, "iPhone", &part("first words"), true, t));
        assert!(s.held(&real).is_empty());
        // What is not there is held by nobody.
        s.hold_at(&real, "iPhone", &part("not in it"), false, Instant::now());
        assert!(s.held(&real).is_empty());
    }

    #[test]
    fn four_of_a_device_and_sixteen_of_a_document() {
        let (d, real, _dirs) = rig();
        let s = &d.shared;
        let now = Instant::now();
        for i in 0..6 {
            s.hold_at(&real, "a", &part(&format!("p{i}")), false, now);
        }
        assert_eq!(s.holding(&real, now).len(), 4);
        for dev in 0..10 {
            for i in 0..4 {
                s.hold_at(&real, &format!("d{dev}"), &part(&format!("p{i}")), false, now);
            }
        }
        assert_eq!(s.holding(&real, now).len(), 16);
    }

    #[test]
    fn a_command_waits_only_for_what_it_changes() {
        let (d, real, _dirs) = rig();
        *d.shared.holds.wait.lock().unwrap() = Some(Duration::from_millis(400));
        d.shared.hold_part(&real, "iPhone", &part("first words"), false);
        let other = |now: &str| Some(now.replace("second words", "2nd"));
        assert_eq!(d.wait_held(&real, other), Duration::ZERO);
        let same = |now: &str| Some(now.replace("first words", "1st"));
        assert!(d.wait_held(&real, same) >= Duration::from_millis(400));
        // Let go meanwhile: it goes on then.
        *d.shared.holds.wait.lock().unwrap() = Some(Duration::from_secs(10));
        std::thread::scope(|sc| {
            sc.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                d.shared.hold_part(&real, "iPhone", &part("first words"), true);
            });
            let waited = d.wait_held(&real, same);
            assert!(waited >= Duration::from_millis(300) && waited < Duration::from_secs(3), "{waited:?}");
        });
    }
}
