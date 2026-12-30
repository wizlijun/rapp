//! A line of the security event ledger (spec §7.2): one thing a device did on this machine, or was refused. Each
//! computer keeps its own (`<RAPP_HOME>/local/sec/events-YYYY-MM-DD.jsonl`) for 30 days; the rules read it through
//! `local::local`. A request is counted by its tier (spec §4.6), not by its op.

use serde::{Deserialize, Serialize};

/// Names (a device chooses its own) are kept to this many characters.
pub const NAME_MAX: usize = 64;

/// The six tiers of what a device asks for (spec §4.6, A2).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    List,
    Term,
    Screen,
    Forward,
    Files,
    Settings,
}

impl Tier {
    /// The serde name: `term`.
    pub fn name(self) -> &'static str {
        match self {
            Tier::List => "list",
            Tier::Term => "term",
            Tier::Screen => "screen",
            Tier::Forward => "forward",
            Tier::Files => "files",
            Tier::Settings => "settings",
        }
    }
}

/// The tier of a request, by its op's snake_case name (`rapp_net::msg::Op`). What the table does not list is `List`;
/// a new op that does something heavier must be added here.
pub fn tier_of(op: &str) -> Tier {
    if op.starts_with("res_") || op.starts_with("doc_") {
        return Tier::Files;
    }
    match op {
        "open_term" | "term_cmd" | "reply_term" | "adopt_term" | "resume_term" | "restore_terms" | "peek" | "open" | "app_cmd" => Tier::Term,
        "watch_screen" | "hand_over" | "kvm_udp" | "no_lock" => Tier::Screen,
        "forward" | "mux" | "share" => Tier::Forward,
        "project_file" | "canvas_files" | "logs" | "auth_get" | "host_get" => Tier::Files,
        "set_trust" | "trust" | "set_approve" | "set_service" | "set_component" | "host_set" | "host_init" | "host_cron" | "host_act" => Tier::Settings,
        _ => Tier::List,
    }
}

/// `s` cut to `NAME_MAX` characters.
pub fn cut(s: &str) -> String {
    s.chars().take(NAME_MAX).collect()
}

fn one() -> u64 {
    1
}

/// One line of the ledger. `ev`: `trust`, `password_locked`, `password_changed`, `session_start`, `forward_open`,
/// `forward_refused`, `share`, `relay_revoked`, `relay_bad_key`, `request`. What a line does not have is not written.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// RFC 3339 UTC.
    pub t: String,
    pub ev: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp8: Option<String>,
    /// The peer's address with its port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
    /// `lan`, `relay`, …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The name the device gave itself, cut to `NAME_MAX`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<Tier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default = "one")]
    pub n: u64,
    /// None: the user's ledger; `prelogin`: Windows' before anyone logs in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
}

impl Event {
    /// An event of `ev` at `t` with nothing else.
    pub fn new(t: &str, ev: &str) -> Event {
        Event {
            t: t.into(),
            ev: ev.into(),
            fp8: None,
            peer: None,
            path: None,
            id: None,
            name: None,
            tier: None,
            op: None,
            result: None,
            reason: None,
            port: None,
            n: 1,
            src: None,
        }
    }
}

/// The events of a ledger file: one JSON object a line; lines that are not one, or have no `t` or `ev`, are skipped.
pub fn parse_lines(text: &str) -> Vec<Event> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<Event>(l.trim()).ok())
        .filter(|e| !e.t.is_empty() && !e.ev.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_follow_the_table() {
        // Spec §4.6; the names are the snake_case of `rapp_net::msg::Op` (every one of the table is there).
        for op in ["open_term", "term_cmd", "reply_term", "adopt_term", "resume_term", "restore_terms", "peek", "open", "app_cmd"] {
            assert_eq!(tier_of(op), Tier::Term, "{op}");
        }
        for op in ["watch_screen", "hand_over", "kvm_udp", "no_lock"] {
            assert_eq!(tier_of(op), Tier::Screen, "{op}");
        }
        for op in ["forward", "mux", "share"] {
            assert_eq!(tier_of(op), Tier::Forward, "{op}");
        }
        for op in ["res_get", "res_put", "doc_read", "doc_get", "project_file", "canvas_files", "logs", "auth_get", "host_get"] {
            assert_eq!(tier_of(op), Tier::Files, "{op}");
        }
        for op in ["set_trust", "trust", "set_approve", "set_service", "set_component", "host_set", "host_init", "host_cron", "host_act"] {
            assert_eq!(tier_of(op), Tier::Settings, "{op}");
        }
        for op in ["ping", "list_apps", "no_such_op", ""] {
            assert_eq!(tier_of(op), Tier::List, "{op}");
        }
        assert_eq!(serde_json::to_string(&Tier::Settings).unwrap(), "\"settings\"");
        assert_eq!(Tier::Forward.name(), "forward");
    }

    #[test]
    fn names_are_cut_to_64() {
        assert_eq!(cut(&"忽".repeat(100)).chars().count(), NAME_MAX);
        assert_eq!(cut("iPhoneDuo"), "iPhoneDuo");
        assert_eq!(cut(""), "");
    }

    #[test]
    fn event_round_trips_and_skips_bad_lines() {
        let line = r#"{"t":"2026-12-30T01:02:03Z","ev":"trust","fp8":"90b4b70c","peer":"27.38.1.2:5000","path":"relay","id":"938893344","name":"iPhoneDuo","tier":"term","op":"open_term","result":"refused","reason":"bad password","port":3000,"n":1,"src":"prelogin"}"#;
        let e: Event = serde_json::from_str(line).unwrap();
        assert_eq!(e.tier, Some(Tier::Term));
        assert_eq!(e.port, Some(3000));
        let back: Event = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back, e);
        // What is not there is not written.
        let bare = Event::new("2026-12-30T01:02:03Z", "share");
        assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"t":"2026-12-30T01:02:03Z","ev":"share","n":1}"#);
        let text = format!("x\n{{}}\n{{\"t\":\"2026-12-30T01:02:03Z\"}}\n\n{line}\n");
        let got = parse_lines(&text);
        assert_eq!(got, vec![e]);
        let n_missing: Event = serde_json::from_str(r#"{"t":"2026-12-30T01:02:03Z","ev":"share"}"#).unwrap();
        assert_eq!(n_missing.n, 1);
    }
}
