//! Who opened a terminal, and who may end it or answer for it: the terminal a command was run in.

use serde::{Deserialize, Serialize};

/// The variable a new terminal's holder finds its [`By`] in, as JSON. The program in the terminal never sees it.
pub const ENV: &str = "RAPP_TERM_BY";

/// The terminal that opened another one with a command. A terminal opened by a person has none.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct By {
    /// The id of the device it is on.
    pub dev: String,
    /// Its whole id, `term:pty:<key>`.
    pub term: String,
    /// What it was called then.
    pub name: String,
}

/// The terminal a command was run in.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Caller {
    pub dev: String,
    /// Its whole id, `term:pty:<key>`.
    pub term: String,
}

/// What the device of a [`Caller`] on another device says of it: only that one can look.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Far {
    /// What the caller is called now.
    pub name: String,
    /// The whole id of a terminal that is gone there.
    #[serde(default)]
    pub gone: Option<String>,
}

/// Whether the terminal that `by` opened is the `caller`'s: it opened it, or the one that did is gone
/// (`parent_gone`) and the caller, on the same device, has its name (`caller_name`) now.
pub fn owns(by: Option<&By>, caller: &Caller, caller_name: Option<&str>, parent_gone: bool) -> bool {
    by.is_some_and(|b| {
        b.dev == caller.dev && (b.term == caller.term || parent_gone && caller_name == Some(b.name.as_str()))
    })
}

/// Who opened this terminal, from [`ENV`]; none when it is not set or cannot be read.
pub(crate) fn from_env() -> Option<By> {
    serde_json::from_str(&std::env::var(ENV).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owns_rules() {
        let by = By { dev: "d1".into(), term: "term:pty:a".into(), name: "boss".into() };
        let caller = |dev: &str, term: &str| Caller { dev: dev.into(), term: term.into() };
        let same = caller("d1", "term:pty:a");
        let later = caller("d1", "term:pty:b");
        // (what, by, caller, the caller's name, the parent is gone, whether it is the caller's)
        for (what, by, who, name, gone, want) in [
            ("opened by a person", None, &same, Some("boss"), true, false),
            ("the parent itself", Some(&by), &same, Some("boss"), false, true),
            ("the parent itself, renamed", Some(&by), &same, None, false, true),
            ("the same id on another device", Some(&by), &caller("d2", "term:pty:a"), Some("boss"), false, false),
            ("the parent is still there", Some(&by), &later, Some("boss"), false, false),
            ("the parent was opened again", Some(&by), &later, Some("boss"), true, true),
            ("another name", Some(&by), &later, Some("boss-2"), true, false),
            ("another device", Some(&by), &caller("d2", "term:pty:b"), Some("boss"), true, false),
            ("a caller with no name", Some(&by), &later, None, true, false),
        ] {
            assert_eq!(owns(by, who, name, gone), want, "{what}");
        }
    }
}
