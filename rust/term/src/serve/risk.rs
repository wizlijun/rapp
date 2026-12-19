//! The 外部风险 marks (external-risk card spec §3) and the external rounds (§6).
//!
//! A terminal marked 外部风险 runs something that people outside can talk to (a bot of a group chat): the service lets the
//! requests run in it do next to nothing, and every row of it has `risk`, for the apps to show the warning. The ids are kept
//! in `risk.json` in the terminal directory, as the kept ones are in `kept.json` ([`super::kept`]), so a serve started again
//! knows them still. A terminal keeps its id when it is put away and taken up again, or restored: the mark stays with it.
//!
//! An external round is a Host terminal's turn on words that came from such a terminal: from when they were sent until the
//! terminal is at rest again, nothing it does is let through by `trust.json` (§6). Kept in memory only.

use crate::pty::local::Status;
use crate::pty::st::St;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The ids (`term:pty:<key>`) of the terminals marked 外部风险.
pub type Risks = Arc<Mutex<BTreeSet<String>>>;

/// The answer to a request a terminal marked 外部风险 may not make: `{"error": RISK_CARD, "msg": RISK_CARD_MSG}`.
pub const RISK_CARD: &str = "risk card";
pub const RISK_CARD_MSG: &str = "外部风险卡片不能做这件事";
/// What a card that asks a person to take the mark off is about (its [`AskOf::key`](super::gate::AskOf::key)), and what
/// its allow button says.
pub const OFF_KEY: &str = "risk:off";
pub const ALLOW_OFF: &str = "允许取消";
/// Its code (`card.allow_code`, i18n spec §2.3).
pub const ALLOW_OFF_CODE: &str = "gate_allow_off";

fn path(term_dir: &Path) -> PathBuf {
    term_dir.join("risk.json")
}

/// The ids in `risk.json`; none when it is not there or cannot be read.
pub fn load(term_dir: &Path) -> BTreeSet<String> {
    std::fs::read(path(term_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Write `ids` to `risk.json`, whole or not at all.
pub fn save(term_dir: &Path, ids: &BTreeSet<String>) -> std::io::Result<()> {
    let to = path(term_dir);
    let tmp = term_dir.join(format!("risk.json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(ids).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, &to).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A terminal's external round: the state's number when it began, and when.
#[derive(Clone, Debug)]
pub struct Round {
    seq: Option<u64>,
    at: Instant,
}

/// The terminals in an external round, by id.
pub type Rounds = Arc<Mutex<HashMap<String, Round>>>;

/// How long a round lasts at most while its terminal stays at rest in the state it had when the round began: the words
/// never set it to work (an older program, a send that did not go in).
pub const ROUND_GRACE: Duration = Duration::from_secs(30);

/// Whether a terminal in `state` is at rest: waiting for the next words, its turn over.
fn at_rest(state: &str) -> bool {
    matches!(state, "idle" | "done" | "error")
}

/// Begins (or begins again) the round of `id`, whose state is `st` now.
pub fn begin(rounds: &Mutex<HashMap<String, Round>>, id: &str, st: Option<&St>) {
    lock(rounds).insert(id.to_string(), Round { seq: st.map(|s| s.seq), at: Instant::now() });
}

/// Whether `round` is over, its terminal's state being `st` now: at rest in a state other than the one the round began in
/// (it went to work on the words and is done), or still in that one after [`ROUND_GRACE`]. A terminal that says no state is
/// never taken for at rest.
pub fn over(round: &Round, st: Option<&St>, now: Instant) -> bool {
    let Some(st) = st.filter(|s| at_rest(&s.state)) else { return false };
    round.seq != Some(st.seq) || now.saturating_duration_since(round.at) >= ROUND_GRACE
}

/// Ends the rounds that are over, as `statuses` (`pty_id` of each) show them; with `whole` (every terminal answered), those of
/// terminals gone as well. Whether any ended.
pub fn look(rounds: &Mutex<HashMap<String, Round>>, statuses: &[Status], whole: bool, id_of: impl Fn(&Status) -> String) -> bool {
    let mut rounds = lock(rounds);
    if rounds.is_empty() {
        return false;
    }
    let now = Instant::now();
    let before = rounds.len();
    rounds.retain(|id, r| match statuses.iter().find(|s| id_of(s) == *id) {
        Some(s) => !over(r, s.st().as_ref(), now),
        None => !whole,
    });
    rounds.len() != before
}

/// Whether `id` is in a round now (as last looked).
pub fn in_round(rounds: &Mutex<HashMap<String, Round>>, id: &str) -> bool {
    lock(rounds).contains_key(id)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_loaded() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(d.path()).is_empty(), "none before");
        let ids: BTreeSet<String> = ["term:pty:a".to_string(), "term:pty:b".to_string()].into();
        save(d.path(), &ids).unwrap();
        assert_eq!(load(d.path()), ids);
        assert!(d.path().join("risk.json").exists());
        std::fs::write(d.path().join("risk.json"), "not json").unwrap();
        assert!(load(d.path()).is_empty(), "an unreadable file is none");
    }

    fn st(state: &str, seq: u64) -> St {
        St { state: state.into(), seq }
    }

    #[test]
    fn a_round_is_over_once_the_terminal_rests_again() {
        let now = Instant::now();
        // Sent while it rested at 4: still 4 is the words not taken up yet.
        let r = Round { seq: Some(4), at: now };
        assert!(!over(&r, Some(&st("idle", 4)), now));
        assert!(!over(&r, Some(&st("working", 5)), now));
        assert!(!over(&r, Some(&st("blocked", 6)), now));
        assert!(over(&r, Some(&st("idle", 7)), now));
        assert!(over(&r, Some(&st("done", 7)), now));
        // Never set to work: over after the grace.
        assert!(over(&r, Some(&st("idle", 4)), now + ROUND_GRACE));
        assert!(!over(&r, Some(&st("working", 4)), now + ROUND_GRACE));
        // One that says no state is never at rest.
        assert!(!over(&r, None, now + ROUND_GRACE * 10));
        // Begun while it worked: the next rest ends it.
        let busy = Round { seq: Some(9), at: now };
        assert!(over(&busy, Some(&st("idle", 10)), now));
        // Begun on one that said nothing: its first rest ends it.
        let none = Round { seq: None, at: now };
        assert!(over(&none, Some(&st("idle", 1)), now));
    }
}
