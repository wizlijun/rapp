//! The state of a Host as the round table shows it (round-table spec 2026-12-22 §8): its program's status (OSC 7501), and
//! whether it waits for the owner to decide something (东家 12-25 定: 有话说 is the owner's to-do only, [`super::asks`]).
//! Answers the owner has not seen are counted ([`unseen`]) but light nothing. Pure.

use super::turns::Row;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    NeedsYou,
    News,
    Working,
    Idle,
    Offline,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::NeedsYou => "needs_you",
            Status::News => "news",
            Status::Working => "working",
            Status::Idle => "idle",
            Status::Offline => "offline",
        }
    }
}

/// The program status of the Host's terminal, as a `term_ls` row has it (`ps`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ps {
    pub state: String,
    pub kind: Option<String>,
    pub msg: Option<String>,
    pub seq: u64,
    pub app: Option<String>,
    pub since: Option<u64>,
}

impl Ps {
    /// The row's `ps`; none when it has none (a program that reports no status).
    pub fn of(row: &Value) -> Option<Ps> {
        let ps = row.get("ps").filter(|p| p.is_object())?;
        let s = |k: &str| ps[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        Some(Ps { state: s("state")?, kind: s("kind"), msg: s("msg"), seq: ps["seq"].as_u64().unwrap_or(0), app: s("app"), since: ps["since"].as_u64() })
    }
}

/// How many of the owner's lines have an answer later than `seen_at` (when he last opened this Host's chat): those of
/// other Hosts, or of nobody, do not count (spec §8, U15). Shown small on its chat and its row of the phone's list only: an
/// answer is no news (东家 12-25).
pub fn unseen(rows: &[Row], seen_at: Option<u64>) -> usize {
    let seen = seen_at.unwrap_or(0);
    rows.iter()
        .filter(|r| match r {
            Row::Turn(t) => t.who.is_me() && t.answer.as_ref().is_some_and(|a| a.at > seen),
            Row::New { .. } => false,
        })
        .count()
}

/// The one state shown: the most pressing (spec §5.3). `asks`: what it waits for the owner to decide (open `emit ask`s);
/// only they are 有话说, and blocked still comes first.
pub fn status(online: bool, ps: Option<&Ps>, asks: usize) -> Status {
    if !online {
        return Status::Offline;
    }
    match ps.map(|p| p.state.as_str()) {
        Some("blocked") => Status::NeedsYou,
        _ if asks > 0 => Status::News,
        Some("working") => Status::Working,
        _ => Status::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::super::turns::{Answer, Turn, Who};
    use super::*;
    use serde_json::json;

    fn ps(state: &str) -> Ps {
        Ps { state: state.into(), ..Default::default() }
    }

    fn turn(who: Who, answered: Option<u64>) -> Row {
        let answer = answered.map(|at| Answer { at, state: "done".into(), text: "x".into(), cut: false, seq: 1 });
        Row::Turn(Box::new(Turn { at: 1, who, text: None, answer, asked: vec![], key: "k".into() }))
    }

    #[test]
    fn offline_beats_everything() {
        assert_eq!(status(false, Some(&ps("blocked")), 3), Status::Offline);
    }

    #[test]
    fn blocked_is_needs_you_even_with_news() {
        assert_eq!(status(true, Some(&ps("blocked")), 2), Status::NeedsYou);
    }

    #[test]
    fn an_ask_beats_working() {
        assert_eq!(status(true, Some(&ps("working")), 1), Status::News);
        assert_eq!(status(true, Some(&ps("working")), 0), Status::Working);
        assert_eq!(status(true, Some(&ps("idle")), 2), Status::News);
    }

    #[test]
    fn error_without_news_is_idle() {
        assert_eq!(status(true, Some(&ps("error")), 0), Status::Idle);
        assert_eq!(status(true, Some(&ps("done")), 0), Status::Idle);
    }

    #[test]
    fn no_ps_is_idle() {
        assert_eq!(status(true, None, 0), Status::Idle);
        assert_eq!(Ps::of(&json!({"id": "t"})), None);
        let p = Ps::of(&json!({"ps": {"state": "blocked", "kind": "permission", "msg": "Run ls?", "seq": 7, "app": "claude-code"}})).unwrap();
        assert_eq!((p.state.as_str(), p.kind.as_deref(), p.msg.as_deref(), p.seq), ("blocked", Some("permission"), Some("Run ls?"), 7));
    }

    #[test]
    fn answers_to_other_hosts_are_not_news() {
        let other = Who::Term { device: Some("3".into()), label: "小布".into(), num: "term:pty:1".into() };
        assert_eq!(unseen(&[turn(other, Some(5)), turn(Who::Own, Some(6))], None), 0);
        assert_eq!(unseen(&[turn(Who::Me, Some(5)), turn(Who::Keys, Some(6)), turn(Who::Me, None)], None), 2);
    }

    #[test]
    fn seen_after_the_answer_clears_it() {
        assert_eq!(unseen(&[turn(Who::Me, Some(5))], Some(5)), 0);
        assert_eq!(unseen(&[turn(Who::Me, Some(5))], Some(4)), 1);
    }
}
