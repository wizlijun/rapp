//! 开机接回 (boot-resume spec §4.1): a program that names its conversations (codex, agy, a claude rApp gave no id) is given the
//! tag `rapp-<key>` once it rested after its first turn, as a park gives it, so that its conversation is taken up by it after the
//! machine starts again. Only `/rename` is sent; nothing is said to the program for anyone.

use super::{park, Shared};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long it rested, and nobody typed, before it is tagged.
pub const QUIET_MS: u64 = 3_000;
/// The most tries for one program.
pub const TRIES: u8 = 3;
/// How long a lookup of its id in its list may take.
const LOOKUP: Duration = Duration::from_secs(5);

/// What the time says about tagging it now.
#[derive(Debug, Clone, Copy)]
pub struct Quiet {
    pub now_ms: u64,
    /// When it came to its status now.
    pub rest_ms: u64,
    /// The last input.
    pub input_ms: u64,
    /// It went to work since it started.
    pub worked: bool,
    /// Its terminal follows the conversation (the timeline is on).
    pub timeline: bool,
    /// It is the Host's terminal: the Host component types into it, and keeps its conversation itself.
    pub host: bool,
}

/// Whether the program of `m` is to be tagged now: as [`park::tag_now`] would, once it rested [`QUIET_MS`] after a turn of
/// its own, nobody typed meanwhile, and it was tried fewer than [`TRIES`] times.
pub fn due(m: &park::Moment, q: Quiet, tries: u8) -> bool {
    q.timeline
        && !q.host
        && q.worked
        && tries < TRIES
        && q.input_ms < q.rest_ms
        && q.now_ms >= q.rest_ms.saturating_add(QUIET_MS)
        && park::tag_now(m, "k").is_some()
}

/// The program the terminal runs, as the looks saw it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Seen {
    pub prog: Option<String>,
    /// Since when it is the one: the look before the first that saw it, which it started after.
    pub since: u64,
    /// The last look (Unix ms).
    pub looked: u64,
}

/// `seen` after a look at `now` that saw `prog`; whether it is another program. Its start is not known, only that it came after
/// the look before: a turn it took before the first look that saw it (a person who answered within its first second) counts.
pub fn look(seen: &mut Seen, prog: Option<&str>, now: u64) -> bool {
    let other = seen.prog.as_deref() != prog;
    if other {
        seen.prog = prog.map(String::from);
        seen.since = seen.looked;
    }
    seen.looked = now;
    other
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Looked at once a second by the holder: tags the program when [`due`], on a task of its own; one at a time.
pub fn tick(shared: &Arc<Shared>) {
    let Some(tap) = shared.tap.get() else { return };
    if shared.parking.load(Ordering::Acquire) || shared.tagging.load(Ordering::Acquire) {
        return;
    }
    let prog = {
        let line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
        park::prog_now(shared, &line)
    };
    let now = now_ms();
    let since = {
        // Another program: it starts over.
        let mut seen = shared.tag_prog.lock().unwrap_or_else(|e| e.into_inner());
        if look(&mut seen, prog.as_deref(), now) {
            shared.tag_tries.store(0, Ordering::Relaxed);
        }
        seen.since
    };
    if prog.is_none() {
        return;
    }
    let q = Quiet {
        now_ms: now,
        rest_ms: shared.seq_ms.load(Ordering::Relaxed),
        input_ms: shared.input_ms.load(Ordering::Relaxed),
        worked: shared.working_ms.load(Ordering::Relaxed) > since,
        timeline: tap.is_on(),
        host: false,
    };
    let tries = shared.tag_tries.load(Ordering::Relaxed);
    if park::moment(shared, |m| due(m, q, tries)) != Some(true) {
        return;
    }
    // Read only now, when all else says yes: a file, once a second for each terminal otherwise.
    let host = shared.local.as_deref().and_then(crate::ai_start::host_now).is_some_and(|h| h == shared.meta.name());
    if host || shared.tagging.swap(true, Ordering::AcqRel) {
        return;
    }
    shared.tag_tries.fetch_add(1, Ordering::Relaxed);
    let sh = shared.clone();
    tokio::spawn(async move {
        let got = park::tag(&sh, tokio::time::Instant::now() + LOOKUP).await;
        if let (Some(got), Some(tap)) = (got, sh.tap.get()) {
            match got {
                Some(c) => tap.convo(c),
                None => tap.untag(),
            }
        }
        sh.tagging.store(false, Ordering::Release);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty::convo::Now;
    use crate::pty::saved::Convo;

    fn m<'a>(prog: &'a str, now: &'a Now) -> park::Moment<'a> {
        park::Moment {
            prog: Some(prog),
            state: Some("idle"),
            typed_since_stop: false,
            typed_since_working: false,
            box_empty: None,
            hides: false,
            now,
        }
    }

    const Q: Quiet = Quiet { now_ms: 10_000, rest_ms: 7_000, input_ms: 5_000, worked: true, timeline: true, host: false };

    #[test]
    fn a_codex_that_rested_three_seconds_after_its_first_turn_is_tagged() {
        let now = Now::default();
        assert!(due(&m("codex", &now), Q, 0));
        assert!(due(&m("agy", &now), Q, 2));
        let claude = park::Moment { box_empty: Some(true), ..m("claude", &now) };
        assert!(due(&claude, Q, 0), "a claude rApp gave no id");
    }

    #[test]
    fn not_before_its_first_turn_nor_too_soon() {
        let now = Now::default();
        assert!(!due(&m("codex", &now), Quiet { worked: false, ..Q }, 0));
        assert!(!due(&m("codex", &now), Quiet { now_ms: 9_999, ..Q }, 0));
        assert!(!due(&park::Moment { state: Some("working"), ..m("codex", &now) }, Q, 0));
    }

    #[test]
    fn no_tag_while_someone_types() {
        let now = Now::default();
        assert!(!due(&m("codex", &now), Quiet { input_ms: 7_500, ..Q }, 0), "typed since it rested");
        assert!(!due(&park::Moment { typed_since_stop: true, ..m("codex", &now) }, Q, 0));
        assert!(!due(&park::Moment { hides: true, ..m("codex", &now) }, Q, 0), "a password, maybe");
        let full = park::Moment { box_empty: Some(false), ..m("claude", &now) };
        assert!(!due(&full, Q, 0), "something in claude's box");
    }

    #[test]
    fn not_one_that_has_a_handle_or_a_name_or_three_tries() {
        let known = Now { known: Some(Convo { prog: "codex".into(), how: "tag".into(), value: "mine".into() }), no_tag: false };
        assert!(!due(&m("codex", &known), Q, 0));
        let named = Now { known: None, no_tag: true };
        assert!(!due(&m("codex", &named), Q, 0), "the owner named it");
        let none = Now::default();
        assert!(!due(&m("codex", &none), Q, TRIES));
        assert!(!due(&m("codex", &none), Quiet { timeline: false, ..Q }, 0));
        assert!(!due(&m("codex", &none), Quiet { host: true, ..Q }, 0), "the Host's own terminal");
    }

    /// A turn the program took before the first look that saw it, as one answered within its first second, counts.
    #[test]
    fn a_turn_before_the_first_look_that_saw_it_counts() {
        let mut s = Seen::default();
        assert!(!look(&mut s, None, 1_000), "the shell, as at the start");
        // It started at 1_200 and worked at 1_400; the next look, at 2_000, is the first to see it.
        assert!(look(&mut s, Some("codex"), 2_000));
        assert!(1_400 > s.since, "{s:?}");
        assert!(!look(&mut s, Some("codex"), 3_000));
        assert_eq!(s.since, 1_000, "the same program: as it was");
        // Another one: from the last look that saw the one before.
        assert!(look(&mut s, Some("agy"), 4_000));
        assert_eq!((s.prog.as_deref(), s.since), (Some("agy"), 3_000));
    }

    #[test]
    fn not_opencode_nor_dsh() {
        let now = Now::default();
        for p in ["opencode", "dsh-tui", "vim"] {
            assert!(!due(&m(p, &now), Q, 0), "{p}");
        }
    }
}
