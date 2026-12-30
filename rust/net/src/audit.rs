//! `local/audit/<date>.jsonl` (exec-permission spec §4.9): every time a terminal had another one do something, every
//! answer to a permission question, every kind opened or closed. One line each, with the command's own words. Only on
//! this device: never synced, never sent to the center service, never read over IPC.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const DIR: &str = "audit";
/// The longest `--days`.
pub const MAX_DAYS: u32 = 366;

/// How it came.
pub mod via {
    pub const SEND: &str = "send";
    pub const OPEN: &str = "open";
    pub const ANSWER: &str = "answer";
    pub const TRUST: &str = "trust";
    pub const HOST_START: &str = "host_start";
    /// A line to a Host (`rapp host send`), sent or refused: `decision` says which, and why not.
    pub const HOST_SEND: &str = "host_send";
    /// A person asked to let a command of a terminal use an app of a computer (`rapp app`), on that terminal's own card.
    pub const APP: &str = "app";
    /// What a kept terminal ran, run again when it was opened again after being taken away (kept-restart spec §6).
    pub const RESTART: &str = "restart";
    /// A rule of `approve.json` taken away (approve-tier spec §3.8).
    pub const APPROVE: &str = "approve";
    /// Empty terminals closed, and cut-off ones taken out of the restore list, at once (term-clean spec §9).
    pub const CLEAN: &str = "clean";
    /// What a clean did, undone.
    pub const CLEAN_UNDO: &str = "clean_undo";
    /// A line to a Host from the Claude app (`rapp mcp`, rapp-mcp spec 2026-12-29 §5.2), sent or refused, as `HOST_SEND`.
    pub const MCP: &str = "mcp";
    /// The owner said a line to a Host in their own round-table window (`rapp chat say --owner`), sent or refused as
    /// `HOST_SEND`'s (round-table spec §9 rule 6).
    pub const ROUNDTABLE: &str = "roundtable";
    /// The round table's TV switched, a channel registered or taken away (`rapp tv`, rapp-tv spec §6): `decision` is the
    /// command (`show`, `meeting`, `add`, `rm`), `text` the title or name, never an address.
    pub const TV: &str = "tv";
}

/// Where a person answered, when that is not the app or the phone.
pub mod at {
    /// In the terminal window the card was shown in, with its own keyboard.
    pub const WINDOW: &str = "window";
}

/// Who did it: a person at the app or the phone, or a command run in a terminal.
pub mod who {
    pub const PERSON: &str = "person";
    pub const TERM: &str = "term";
    /// A rule of `approve.json` answered for the person who gave it (approve-tier spec §3.7).
    pub const RULE: &str = "rule";
    /// The Claude app, through `rapp mcp` (rapp-mcp spec §5.2).
    pub const MCP: &str = "mcp";
    /// The owner, proved by the owner's token (`via::ROUNDTABLE`); `device`: the one they said it on, when another.
    pub const OWNER: &str = "owner";
}

/// What came of it.
pub mod decision {
    /// Open already: done without asking.
    pub const OPEN: &str = "open";
    pub const ALLOWED_ONCE: &str = "allowed_once";
    pub const DENIED: &str = "denied";
    pub const VOID: &str = "void";
    pub const EXPIRED: &str = "expired";
    /// A terminal wanted to answer, and rapp did not let it.
    pub const REFUSED: &str = "refused";
    /// A person answered a permission question, and which choice is not known.
    pub const ANSWERED: &str = "answered";
    /// A kind was opened, or closed.
    pub const OPENED: &str = "opened";
    pub const CLOSED: &str = "closed";
    /// A person took back an allow (the "regret" mark on a line).
    pub const REGRETTED: &str = "regretted";
    /// A person said no to a proposal.
    pub const DECLINED: &str = "declined";
    /// A person allowed a question, and the same kind from then on in that session, or in that project (approve-tier
    /// spec §3.6).
    pub const ALLOWED_SESSION: &str = "allowed_session";
    pub const ALLOWED_PROJECT: &str = "allowed_project";
    /// A rule of `approve.json` allowed a question (§3.7): `by` has the rules.
    pub const ALLOWED_BY_RULE: &str = "allowed_by_rule";
    /// Terminals a clean closed were opened again, or put back in the restore list.
    pub const REOPENED: &str = "reopened";
}

/// A terminal: its id, its name, and its directory then.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Term {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

/// One line.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// Milliseconds.
    pub ts: u64,
    pub via: String,
    pub who: String,
    /// The device the person was at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<Term>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Term>,
    /// The terminals, when it was done to more than one (a clean).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Term>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kind: Vec<String>,
    /// Which of the 4 that are always asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub never: Option<String>,
    /// The command's or the question's own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub decision: String,
    /// What the person said with a no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// The line this one is about (a regret or a decline points at the allow).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
    /// The kinds a proposal or handover covers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<String>,
    /// Whether the Host was the one that acted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<bool>,
    /// Where the person answered ([`at`]); none in the app or on the phone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

pub fn dir(root: &Path) -> PathBuf {
    crate::config::local(root).join(DIR)
}

fn file(root: &Path, day: chrono::NaiveDate) -> PathBuf {
    dir(root).join(format!("{}.jsonl", day.format("%Y-%m-%d")))
}

/// Adds `line` to the file of its day (local time), in one write; the directory is 0700, the file 0600.
pub fn append(root: &Path, line: &Line) -> std::io::Result<()> {
    use chrono::TimeZone;
    let day = chrono::Local.timestamp_millis_opt(line.ts as i64).single().unwrap_or_else(chrono::Local::now).date_naive();
    let mut text = serde_json::to_string(line).map_err(std::io::Error::other)?;
    text.push('\n');
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    let mut open = std::fs::OpenOptions::new();
    open.append(true).create(true);
    #[cfg(unix)]
    {
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    }
    make.create(dir(root))?;
    #[cfg(windows)]
    let _ = crate::private::file(&dir(root));
    open.open(file(root, day))?.write_all(text.as_bytes())
}

/// The lines of the `days` days up to `today` (at most `MAX_DAYS`), oldest first; lines that cannot be read are passed over.
pub fn read(root: &Path, days: u32, today: chrono::NaiveDate) -> Vec<Line> {
    let mut out = Vec::new();
    for back in (0..days.clamp(1, MAX_DAYS)).rev() {
        let Some(day) = today.checked_sub_days(chrono::Days::new(back.into())) else { continue };
        let Ok(text) = std::fs::read_to_string(file(root, day)) else { continue };
        out.extend(text.lines().filter_map(|l| serde_json::from_str::<Line>(l).ok()));
    }
    out.sort_by_key(|l| l.ts);
    out
}

/// Now, in milliseconds.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(y: i32, m: u32, d: u32, h: u32) -> u64 {
        chrono::Local.with_ymd_and_hms(y, m, d, h, 0, 0).single().unwrap().timestamp_millis() as u64
    }

    fn line(ts: u64, text: &str) -> Line {
        Line { ts, via: via::SEND.into(), who: who::TERM.into(), text: Some(text.into()), decision: decision::OPEN.into(), ..Default::default() }
    }

    #[test]
    fn audit_lines_go_to_todays_file() {
        let d = tempfile::tempdir().unwrap();
        append(d.path(), &line(at(2026, 12, 9, 10), "ls")).unwrap();
        append(d.path(), &line(at(2026, 12, 9, 11), "cargo test")).unwrap();
        let f = dir(d.path()).join("2026-12-09.jsonl");
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text.lines().count(), 2);
        let first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        let keys: Vec<&str> = first.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["decision", "text", "ts", "via", "who"], "nothing empty is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir(d.path())).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn new_fields_round_trip() {
        let full = Line { ts: 1, decision: decision::REGRETTED.into(), of: Some(7), by: vec!["touch".into()], host: Some(true), at: Some(at::WINDOW.into()), ..Default::default() };
        let v = serde_json::to_value(&full).unwrap();
        assert_eq!(v["of"], 7);
        assert_eq!(v["by"], serde_json::json!(["touch"]));
        assert_eq!(v["host"], true);
        assert_eq!(v["at"], "window");
        assert_eq!(serde_json::from_value::<Line>(v).unwrap(), full);
        let bare = serde_json::to_value(Line { ts: 1, decision: "open".into(), ..Default::default() }).unwrap();
        for k in ["of", "by", "host", "at"] {
            assert!(bare.get(k).is_none(), "{k} is not written when empty");
        }
    }

    #[test]
    fn read_takes_the_last_n_days() {
        let d = tempfile::tempdir().unwrap();
        append(d.path(), &line(at(2026, 12, 9, 10), "today")).unwrap();
        append(d.path(), &line(at(2026, 12, 8, 23), "yesterday")).unwrap();
        append(d.path(), &line(at(2026, 12, 1, 9), "long ago")).unwrap();
        let mut f = std::fs::OpenOptions::new().append(true).open(dir(d.path()).join("2026-12-09.jsonl")).unwrap();
        f.write_all(b"{bad\n").unwrap();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let texts = |days| read(d.path(), days, today).into_iter().map(|l| l.text.unwrap()).collect::<Vec<_>>();
        assert_eq!(texts(1), ["today"]);
        assert_eq!(texts(0), ["today"], "at least today");
        assert_eq!(texts(2), ["yesterday", "today"]);
        assert_eq!(texts(30), ["long ago", "yesterday", "today"]);
    }
}
