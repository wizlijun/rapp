//! What a placement round changed that the log should say (owner feedback 2026-12-31, problem 2, 「抢端口」): a map
//! that ended off the number it wanted and what holds that number here, a map back on its number, a map for a lease
//! made or gone. Before this nothing was written when a map yielded, so a 「这台上是 X（Y 被占）」 left no trace of
//! who had Y. Only state and reasons go in: device IDs, port numbers, which kind of holder; nothing that is carried.

use crate::maps::{Map, Maps};
use serde_json::{json, Value};

/// A map as it was before a round: the map, and whether it was one for a lease.
pub type Was = (Map, bool);

impl Maps {
    /// Every map and whether it is for a lease, to compare a round against (`moved`).
    pub fn snapshot(&self) -> Vec<Was> {
        self.list().into_iter().map(|m| {
            let lease = self.is_lease(&m.id, m.port);
            (m, lease)
        }).collect()
    }
}

/// The number a map is to be on: the sharer's own port for a lease, else its share number (None: any port does).
fn target((m, lease): &Was) -> Option<u16> {
    if *lease {
        (m.port != 0).then_some(m.port)
    } else {
        m.wanted
    }
}

/// What holds `number` here, for a map that could not have it: this device's own share (`mine`), another map (with
/// its device and port), a program that answers on it, or nothing that answers now (a listener that was closing, a
/// port the system keeps, one held without listening).
fn holder(number: u16, me: &Map, after: &[Was], mine: &[u16], answers: &dyn Fn(u16) -> bool) -> Value {
    if mine.contains(&number) {
        return json!({"by": "own_share"});
    }
    if let Some((m, _)) = after.iter().find(|(m, _)| m.local == number && !(m.id == me.id && m.port == me.port)) {
        return json!({"by": "map", "by_id": m.id, "by_port": m.port});
    }
    if answers(number) {
        json!({"by": "program"})
    } else {
        json!({"by": "none_answers"})
    }
}

/// The events of a round from `before` to `after`, as (event, fields): `map_yielded` for a map that is now off its
/// number and was not so before (new, or moved, or its number changed), `map_number_back` for one that is on it again,
/// `lease_mapped` for a new map for a lease, `lease_map_gone` for one that is no longer there. A map that stays as it
/// was says nothing, so a table asked again every minute writes nothing. `answers` tells whether a program answers on
/// a port (`!free`); `mine` are this device's own share numbers.
pub fn moves(before: &[Was], after: &[Was], mine: &[u16], answers: &dyn Fn(u16) -> bool) -> Vec<(&'static str, Value)> {
    let was = |m: &Map| before.iter().find(|(b, _)| b.id == m.id && b.port == m.port);
    let mut out = Vec::new();
    for a in after {
        let (m, lease) = a;
        let b = was(m);
        if *lease && !b.is_some_and(|b| b.1) {
            out.push(("lease_mapped", json!({"id": m.id, "port": m.port, "local": m.local})));
        }
        let Some(number) = target(a) else { continue };
        let same = b.is_some_and(|b| b.0.local == m.local && target(b) == Some(number));
        if m.local != number && !same {
            let mut v = json!({"id": m.id, "port": m.port, "wanted": number, "local": m.local, "lease": lease});
            if let (Value::Object(v), Value::Object(h)) = (&mut v, holder(number, m, after, mine, answers)) {
                v.extend(h);
            }
            out.push(("map_yielded", v));
        } else if m.local == number && b.is_some_and(|b| b.0.local != number) {
            out.push(("map_number_back", json!({"id": m.id, "port": m.port, "local": m.local, "from": b.map(|b| b.0.local)})));
        }
    }
    for (m, lease) in before {
        if *lease && !after.iter().any(|(a, _)| a.id == m.id && a.port == m.port) {
            out.push(("lease_map_gone", json!({"id": m.id, "port": m.port, "local": m.local})));
        }
    }
    out
}

/// `moves` from `before` to the table as it is now, each with `at` (which step made the round: `refresh`, `ensure`,
/// `lease`, `unlease`). Whether a program answers is asked only of a number a map just yielded.
pub fn moved(before: &[Was], maps: &Maps, mine: &[u16], at: &str) -> Vec<(&'static str, Value)> {
    let mut out = moves(before, &maps.snapshot(), mine, &|n| !crate::maps::free(n));
    for (_, v) in &mut out {
        v["at"] = json!(at);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, port: u16, local: u16, wanted: Option<u16>) -> Map {
        Map { id: id.into(), port, local, wanted }
    }

    const NOBODY: &dyn Fn(u16) -> bool = &|_| false;

    #[test]
    fn a_new_map_off_its_number_says_what_holds_it() {
        let after = vec![(m("a", 8000, 28001, Some(28000)), false)];
        let got = moves(&[], &after, &[], &|n| n == 28000);
        assert_eq!(got, vec![("map_yielded", json!({"id": "a", "port": 8000, "wanted": 28000, "local": 28001, "lease": false, "by": "program"}))]);
        assert_eq!(moves(&[], &after, &[], NOBODY)[0].1["by"], "none_answers");
        assert_eq!(moves(&[], &after, &[28000], NOBODY)[0].1["by"], "own_share");
    }

    #[test]
    fn another_map_on_the_number_is_named() {
        let after = vec![(m("b", 22, 28000, Some(28000)), false), (m("a", 8000, 28001, Some(28000)), false)];
        let got = moves(&[], &after, &[], NOBODY);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1, json!({"id": "a", "port": 8000, "wanted": 28000, "local": 28001, "lease": false, "by": "map", "by_id": "b", "by_port": 22}));
    }

    #[test]
    fn a_map_that_stays_as_it_was_says_nothing() {
        let t = vec![(m("a", 8000, 28001, Some(28000)), false), (m("a", 22, 28002, None), false), (m("b", 3000, 3000, None), true)];
        assert_eq!(moves(&t, &t, &[], &|_| true), vec![]);
    }

    #[test]
    fn a_map_back_on_its_number_and_one_that_moves_off_it() {
        let before = vec![(m("a", 8000, 28001, Some(28000)), false), (m("a", 22, 28005, Some(28005)), false)];
        let after = vec![(m("a", 8000, 28000, Some(28000)), false), (m("a", 22, 28006, Some(28005)), false)];
        let got = moves(&before, &after, &[], NOBODY);
        assert_eq!(got[0], ("map_number_back", json!({"id": "a", "port": 8000, "local": 28000, "from": 28001})));
        assert_eq!((got[1].0, &got[1].1["wanted"], &got[1].1["local"]), ("map_yielded", &json!(28005), &json!(28006)));
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn a_lease_map_made_on_its_port_and_gone() {
        let lease = vec![(m("b", 5173, 5173, None), true)];
        assert_eq!(moves(&[], &lease, &[], NOBODY), vec![("lease_mapped", json!({"id": "b", "port": 5173, "local": 5173}))]);
        assert_eq!(moves(&lease, &[], &[], NOBODY), vec![("lease_map_gone", json!({"id": "b", "port": 5173, "local": 5173}))]);
        // Off its port here: it yielded, and what had the port is said.
        let off = vec![(m("b", 5173, 28000, None), true)];
        let got = moves(&[], &off, &[], &|n| n == 5173);
        assert_eq!(got[0].0, "lease_mapped");
        assert_eq!((got[1].0, &got[1].1["wanted"], &got[1].1["by"], &got[1].1["lease"]), ("map_yielded", &json!(5173), &json!("program"), &json!(true)));
    }

    #[test]
    fn a_map_with_no_number_never_yields() {
        assert_eq!(moves(&[], &[(m("a", 8000, 28003, None), false)], &[], &|_| true), vec![]);
    }
}
