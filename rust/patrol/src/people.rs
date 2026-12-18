//! Who is the Host's (adopt-term spec §2.1.3): one rule for the patrol and rapp-term alike (and the app's Dart, with the same
//! cases in `testdata/host_people.json`).
//!
//! On device D, the terminal T is the Host's when D has a Host terminal H (a row with `host_agent`, not dead), T is not H, and
//! from T up the chain of who opened it (each step on D, at most [`STEPS`] steps, never round in a circle) a row `adopted` is
//! met on the way (T itself too), or H is reached. Which came first says how: [`Whose::Adopted`] (the owner handed it, or
//! one it opened, to the Host: a question in it goes to the owner) or [`Whose::Host`] (the Host's own crew).

use std::collections::{BTreeMap, BTreeSet};

/// The most steps up the chain.
pub const STEPS: usize = 8;

/// One terminal as the rule sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub id: String,
    /// The device and terminal that opened it; none when a person did.
    pub by: Option<(String, String)>,
    pub host_agent: bool,
    pub adopted: bool,
    pub dead: bool,
}

/// How a terminal is the Host's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// The Host opened it, or one that it opened did.
    Host,
    /// It was handed to the Host, or one handed to it opened it.
    Adopted,
}

impl Whose {
    pub fn word(self) -> &'static str {
        match self {
            Whose::Host => "host",
            Whose::Adopted => "adopted",
        }
    }
}

/// The Host's terminals among `rows` (and `old`, the last look's, which still count when gone) of the device `dev`, and how
/// each is. Parents are looked for in `rows` first. None without a live Host terminal in `rows`. With no `dev` known, the
/// device of a step is not looked at.
pub fn host_people(dev: Option<&str>, rows: &[Node], old: &[Node]) -> BTreeMap<String, Whose> {
    let hosts: BTreeSet<&str> = rows.iter().filter(|r| r.host_agent && !r.dead).map(|r| r.id.as_str()).collect();
    let mut out = BTreeMap::new();
    if hosts.is_empty() {
        return out;
    }
    let all: Vec<&Node> = rows.iter().chain(old.iter().filter(|o| !rows.iter().any(|r| r.id == o.id))).collect();
    let find = |id: &str| all.iter().copied().find(|n| n.id == id);
    for t in all.iter().copied().filter(|t| !hosts.contains(t.id.as_str()) && !t.host_agent) {
        if let Some(w) = whose_of(dev, &hosts, t, &find) {
            out.insert(t.id.clone(), w);
        }
    }
    out
}

fn whose_of<'a>(dev: Option<&str>, hosts: &BTreeSet<&str>, t: &'a Node, find: &impl Fn(&str) -> Option<&'a Node>) -> Option<Whose> {
    let mut seen = BTreeSet::new();
    let mut cur = t;
    for step in 0.. {
        if cur.adopted {
            return Some(Whose::Adopted);
        }
        if step == STEPS || !seen.insert(cur.id.as_str()) {
            return None;
        }
        let (d, term) = cur.by.as_ref()?;
        if dev.is_some_and(|dev| dev != d) {
            return None;
        }
        if hosts.contains(term.as_str()) {
            return Some(Whose::Host);
        }
        cur = find(term)?;
    }
    None
}

/// A [`Node`] of a row as `rapp term ls --json` (or rapp-term's list) has it.
pub fn node_of(v: &serde_json::Value) -> Node {
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let by = v["by"]["term"].as_str().map(|t| (s(&v["by"]["dev"]), t.to_string()));
    Node { id: s(&v["id"]), by, host_agent: v["host_agent"] == true, adopted: v["adopted"] == true, dead: v["dead"] == true }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The cases the app's Dart runs too.
    #[test]
    fn the_shared_cases() {
        let cases: Value = serde_json::from_str(include_str!("../testdata/host_people.json")).unwrap();
        let cases = cases["cases"].as_array().unwrap();
        assert!(cases.len() >= 8);
        for c in cases {
            let nodes = |k: &str| c[k].as_array().into_iter().flatten().map(node_of).collect::<Vec<_>>();
            let got = host_people(c["dev"].as_str(), &nodes("rows"), &nodes("old"));
            let got: BTreeMap<String, String> = got.into_iter().map(|(k, w)| (k, w.word().to_string())).collect();
            let want: BTreeMap<String, String> = serde_json::from_value(c["want"].clone()).unwrap();
            assert_eq!(got, want, "{}", c["what"]);
        }
    }
}
