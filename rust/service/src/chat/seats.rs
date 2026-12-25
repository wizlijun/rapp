//! Where each Host sits, who sits at the seat of honor, who takes up what is said to everyone, and when the owner last saw
//! each one's chat (round-table spec 2026-12-22 §5.1, §7.3, §8; plan R1, R7). One document: the center service's prefs
//! document `chat` when there is one, else a file of this device.
//!
//! The order of `seats` is the only order (rt-ring 12-25): the first `first` of them are the round table's first ring, as
//! the owner put them; the rest sit behind it by when each Host started (`joined`, its profile's `since`, 入职日), the earliest
//! nearest, and the order is kept so every time the seats are written. A Host whose start is not known sits behind those
//! whose start is, in the order it came. So a seat moved into the first ring stays there, the one it pushes out goes back
//! to where its start puts it, and a move among the rows behind does not stay.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The name of the prefs document, and of the file (with `.json`) without a center service.
pub const DOC: &str = "chat";
/// The most seats kept (devices); more are not added.
pub const MAX_SEATS: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seats {
    /// Device ids, nearest first.
    pub seats: Vec<String>,
    pub honor: Option<String>,
    pub lead: Option<String>,
    /// Seats taken away by hand: not added again by themselves.
    pub gone: Vec<String>,
    /// When the owner last saw each one's chat, in Unix seconds.
    pub seen: BTreeMap<String, u64>,
    /// How many seats the first ring holds as set (3…8); none: [`rapp_canvas::RING_FIRST`].
    pub first: Option<usize>,
    /// When each Host started (`YYYY-MM-DD`, its profile's `since`, 入职日), as last read from its device.
    pub joined: BTreeMap<String, String>,
    /// Each seat's Host's and device's names as last seen, for a device this one does not know: `(name, device_name)`.
    pub names: BTreeMap<String, (String, String)>,
    /// What the document has that this version does not know: written back as it was.
    pub rest: Map<String, Value>,
}

/// Whether `s` is a day as a profile's `since` has it: `YYYY-MM-DD`.
pub fn is_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

/// The document's own keys: the others are kept in `rest`.
const KEYS: [&str; 9] = ["v", "seats", "honor", "lead", "gone", "seen", "first", "joined", "names"];

fn ids(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 64) {
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    out
}

impl Seats {
    /// What is not as it should be is as if it were not there.
    pub fn from_json(v: &Value) -> Seats {
        let one = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        let seen = v["seen"].as_object().map(|o| o.iter().filter_map(|(k, t)| Some((k.clone(), t.as_u64()?))).collect()).unwrap_or_default();
        let mut seats = ids(&v["seats"]);
        seats.truncate(MAX_SEATS);
        let first = v["first"]
            .as_u64()
            .map(|n| n as usize)
            .filter(|n| (rapp_canvas::RING_FIRST_MIN..=rapp_canvas::RING_FIRST_MAX).contains(n));
        let joined = v["joined"]
            .as_object()
            .map(|o| o.iter().filter_map(|(k, d)| Some((k.clone(), d.as_str().filter(|d| is_day(d))?.to_string()))).collect())
            .unwrap_or_default();
        let names = v["names"]
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, n)| {
                        let s = |f: &str| n[f].as_str().filter(|s| !s.is_empty() && s.len() <= 200).map(String::from);
                        Some((k.clone(), (s("name")?, s("device_name").unwrap_or_default())))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let rest = v.as_object().map(|o| o.iter().filter(|(k, _)| !KEYS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        Seats { seats, honor: one("honor"), lead: one("lead"), gone: ids(&v["gone"]), seen, first, joined, names, rest }
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({"v": 1, "seats": self.seats, "honor": self.honor, "lead": self.lead, "gone": self.gone, "seen": self.seen});
        if let Some(f) = self.first {
            v["first"] = json!(f);
        }
        if !self.joined.is_empty() {
            v["joined"] = json!(self.joined);
        }
        if !self.names.is_empty() {
            v["names"] = self.names.iter().map(|(k, (n, d))| (k.clone(), json!({"name": n, "device_name": d}))).collect::<Map<_, _>>().into();
        }
        for (k, x) in &self.rest {
            v[k] = x.clone();
        }
        v
    }

    /// How many seats the first ring holds.
    pub fn first(&self) -> usize {
        self.first.unwrap_or(rapp_canvas::RING_FIRST)
    }

    /// The seats in their order: the first ring's as they are, the rest by when each Host started (none known: behind,
    /// as they came). Whether that is how they already were.
    pub fn ordered(mut self) -> (Seats, bool) {
        let f = self.first().min(self.seats.len());
        let mut back: Vec<(usize, String)> = self.seats.split_off(f).into_iter().enumerate().collect();
        let before: Vec<usize> = back.iter().map(|(i, _)| *i).collect();
        back.sort_by(|(i, a), (j, b)| match (self.joined.get(a), self.joined.get(b)) {
            (Some(x), Some(y)) => x.cmp(y).then(i.cmp(j)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => i.cmp(j),
        });
        let same = back.iter().map(|(i, _)| *i).eq(before);
        self.seats.extend(back.into_iter().map(|(_, d)| d));
        (self, same)
    }

    /// With the first ring holding `n` (3…8), the rest behind it by when they started.
    pub fn set_first(mut self, n: usize) -> Result<Seats, &'static str> {
        if !(rapp_canvas::RING_FIRST_MIN..=rapp_canvas::RING_FIRST_MAX).contains(&n) {
            return Err("bad first");
        }
        self.first = Some(n);
        Ok(self.ordered().0)
    }

    /// With what is known now of when each Host started and what it and its device are called (`(device, name,
    /// device_name, since)`), the rows behind in order again; whether that changed anything.
    pub fn with_known(mut self, known: &[(String, String, String, Option<String>)]) -> (Seats, bool) {
        let mut changed = false;
        for (d, name, dname, since) in known {
            if !name.is_empty() && self.names.get(d) != Some(&(name.clone(), dname.clone())) {
                self.names.insert(d.clone(), (name.clone(), dname.clone()));
                changed = true;
            }
            if let Some(s) = since.as_ref().filter(|s| is_day(s)) {
                if self.joined.get(d) != Some(s) {
                    self.joined.insert(d.clone(), s.clone());
                    changed = true;
                }
            }
        }
        let (s, same) = self.ordered();
        (s, changed || !same)
    }

    /// With a seat for each of `on_duty` (devices whose Host is on) that has none and was not taken away: the last of the
    /// rows behind it by when it started (in the first ring while that has room); and whether that changed anything. Nobody
    /// else moves, but for a back row not in order yet.
    pub fn with_hosts(mut self, on_duty: &[String]) -> (Seats, bool) {
        let mut changed = false;
        for d in on_duty {
            if self.seats.len() < MAX_SEATS && !self.seats.contains(d) && !self.gone.contains(d) {
                self.seats.push(d.clone());
                changed = true;
            }
        }
        let (s, same) = self.ordered();
        (s, changed || !same)
    }

    /// The seat of honor: the one set, if it still has a seat, else the nearest (on the owner's left).
    pub fn honor(&self) -> Option<&str> {
        self.honor.as_deref().filter(|h| self.seats.iter().any(|s| s == h)).or(self.seats.first().map(String::as_str))
    }

    /// Who takes up what is said to everyone: the one set, if it still has a seat, else the seat of honor.
    pub fn lead(&self) -> Option<&str> {
        self.lead.as_deref().filter(|h| self.seats.iter().any(|s| s == h)).or_else(|| self.honor())
    }

    /// The seats in the order `order` (nearest first); those not named keep their order behind them. A device named twice is
    /// `duplicate`; one named that had no seat gets one (and is no longer taken away).
    pub fn set(mut self, order: &[String]) -> Result<Seats, &'static str> {
        let mut new: Vec<String> = Vec::new();
        for d in order {
            if new.contains(d) {
                return Err("duplicate");
            }
            if d.is_empty() || d.len() > 64 {
                return Err("unknown seat");
            }
            new.push(d.clone());
        }
        let rest: Vec<String> = self.seats.iter().filter(|s| !new.contains(s)).cloned().collect();
        new.extend(rest);
        new.truncate(MAX_SEATS);
        self.gone.retain(|g| !new.contains(g));
        self.seats = new;
        Ok(self.ordered().0)
    }

    /// Without the seat of `dev`, which is not added again by itself.
    pub fn remove(mut self, dev: &str) -> Result<Seats, &'static str> {
        if !self.seats.iter().any(|s| s == dev) {
            return Err("unknown seat");
        }
        self.seats.retain(|s| s != dev);
        if !self.gone.iter().any(|g| g == dev) {
            self.gone.push(dev.to_string());
        }
        Ok(self)
    }

    pub fn set_honor(mut self, dev: &str) -> Result<Seats, &'static str> {
        if !self.seats.iter().any(|s| s == dev) {
            return Err("unknown seat");
        }
        self.honor = Some(dev.to_string());
        Ok(self)
    }

    pub fn set_lead(mut self, dev: &str) -> Result<Seats, &'static str> {
        if !self.seats.iter().any(|s| s == dev) {
            return Err("unknown seat");
        }
        self.lead = Some(dev.to_string());
        Ok(self)
    }

    /// Seen at `at`: never earlier than it was.
    pub fn see(mut self, dev: &str, at: u64) -> Seats {
        let t = self.seen.entry(dev.to_string()).or_insert(0);
        *t = (*t).max(at);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    fn seats(s: &[&str]) -> Seats {
        Seats { seats: v(s), ..Default::default() }
    }

    #[test]
    fn new_hosts_sit_furthest_and_others_stay() {
        let (s, changed) = seats(&["b", "a"]).with_hosts(&v(&["a", "c", "b", "d"]));
        assert_eq!((s.seats, changed), (v(&["b", "a", "c", "d"]), true));
        let (_, changed) = seats(&["a"]).with_hosts(&v(&["a"]));
        assert!(!changed);
    }

    #[test]
    fn a_removed_seat_is_not_added_back() {
        let s = seats(&["a", "b"]).remove("a").unwrap();
        let (s, changed) = s.with_hosts(&v(&["a", "b"]));
        assert_eq!((s.seats.clone(), changed), (v(&["b"]), false));
        assert_eq!(s.clone().remove("x"), Err("unknown seat"));
        // Set by hand, it is back.
        assert_eq!(s.set(&v(&["a"])).unwrap().seats, v(&["a", "b"]));
    }

    #[test]
    fn honor_defaults_to_the_nearest_seat() {
        assert_eq!(seats(&["a", "b"]).honor(), Some("a"));
        assert_eq!(seats(&["a", "b"]).set_honor("b").unwrap().honor(), Some("b"));
        assert_eq!(seats(&[]).honor(), None);
        let gone = Seats { honor: Some("x".into()), ..seats(&["a"]) };
        assert_eq!(gone.honor(), Some("a"));
        assert_eq!(seats(&["a"]).set_honor("x"), Err("unknown seat"));
    }

    #[test]
    fn lead_defaults_to_honor() {
        let s = seats(&["a", "b"]).set_honor("b").unwrap();
        assert_eq!(s.lead(), Some("b"));
        assert_eq!(s.set_lead("a").unwrap().lead(), Some("a"));
    }

    #[test]
    fn seen_never_goes_back() {
        let s = Seats::default().see("a", 10).see("a", 5);
        assert_eq!(s.seen["a"], 10);
    }

    #[test]
    fn set_refuses_duplicates() {
        assert_eq!(seats(&["a", "b", "c"]).set(&v(&["c", "c"])), Err("duplicate"));
        assert_eq!(seats(&["a", "b", "c"]).set(&v(&["c", "a"])).unwrap().seats, v(&["c", "a", "b"]));
    }

    fn since(s: Seats, days: &[(&str, &str)]) -> Seats {
        let known: Vec<_> = days.iter().map(|(d, s)| (d.to_string(), String::new(), String::new(), Some(s.to_string()))).collect();
        s.with_known(&known).0
    }

    #[test]
    fn the_rows_behind_go_by_when_they_started() {
        // Eight seats, the first ring of 6 as put; g and h behind by their start, the earlier first.
        let s = since(seats(&["a", "b", "c", "d", "e", "f", "h", "g"]), &[("g", "2026-12-04"), ("h", "2026-12-20")]);
        assert_eq!(s.seats, v(&["a", "b", "c", "d", "e", "f", "g", "h"]));
        // Not known: behind those that are, as they came.
        let s = since(seats(&["a", "b", "c", "d", "e", "f", "x", "h", "g"]), &[("g", "2026-12-04"), ("h", "2026-12-20")]);
        assert_eq!(s.seats[6..], v(&["g", "h", "x"]));
        // A new Host: the end of the last row; another with an earlier start goes before it.
        let (s2, changed) = s.clone().with_hosts(&v(&["y"]));
        assert_eq!((s2.seats[6..].to_vec(), changed), (v(&["g", "h", "x", "y"]), true));
        let s3 = since(s2, &[("y", "2026-12-01")]);
        assert_eq!(s3.seats[6..], v(&["y", "g", "h", "x"]));
        // In the first ring while it has room.
        assert_eq!(seats(&["a", "b"]).with_hosts(&v(&["c"])).0.seats, v(&["a", "b", "c"]));
    }

    #[test]
    fn a_move_into_the_first_ring_stays_and_a_move_behind_does_not() {
        let base = since(seats(&["a", "b", "c", "d", "e", "f", "g", "h"]), &[("f", "2026-12-10"), ("g", "2026-12-04"), ("h", "2026-12-20")]);
        // h to the front: f is pushed out, behind by its start (between g and h's old place).
        let s = base.clone().set(&v(&["h"])).unwrap();
        assert_eq!(s.seats, v(&["h", "a", "b", "c", "d", "e", "g", "f"]));
        // h moved before g, behind: back as it was.
        let s = base.clone().set(&v(&["a", "b", "c", "d", "e", "f", "h", "g"])).unwrap();
        assert_eq!(s.seats, base.seats);
    }

    #[test]
    fn the_first_ring_holds_three_to_eight() {
        let s = since(seats(&["a", "b", "c", "d", "e", "f", "g"]), &[("c", "2026-12-20"), ("d", "2026-12-01")]);
        assert_eq!(s.first(), 6);
        // Down to 3: d starts before c, e, f, g (unknown) after.
        let s = s.set_first(3).unwrap();
        assert_eq!((s.first(), s.seats.clone()), (3, v(&["a", "b", "c", "d", "e", "f", "g"])));
        let s = Seats { seats: v(&["a", "b", "c", "e", "d", "f", "g"]), ..s }.ordered().0;
        assert_eq!(s.seats, v(&["a", "b", "c", "d", "e", "f", "g"]));
        assert_eq!(s.clone().set_first(2), Err("bad first"));
        assert_eq!(s.clone().set_first(9), Err("bad first"));
        assert_eq!(s.set_first(8).unwrap().first(), 8);
    }

    #[test]
    fn what_this_version_does_not_know_is_kept() {
        let v0 = json!({"v": 1, "seats": ["a"], "first": 4, "joined": {"a": "2026-12-04", "b": "12/04"}, "names": {"a": {"name": "小布", "device_name": "Xiaobu"}, "c": {}}, "later": {"x": 1}});
        let s = Seats::from_json(&v0);
        assert_eq!((s.first, s.joined.len(), s.names["a"].clone()), (Some(4), 1, ("小布".to_string(), "Xiaobu".to_string())));
        assert_eq!(s.names.len(), 1);
        let back = s.to_json();
        assert_eq!((back["later"].clone(), back["first"].clone(), back["names"]["a"]["name"].clone()), (json!({"x": 1}), json!(4), json!("小布")));
        assert_eq!(Seats::from_json(&json!({"first": 12})).first, None);
        // Nothing new: no change, nothing written.
        let known = vec![("a".to_string(), "小布".to_string(), "Xiaobu".to_string(), Some("2026-12-04".to_string()))];
        assert!(!s.clone().with_known(&known).1);
        assert!(s.with_known(&[("a".into(), "小布".into(), "M4".into(), None)]).1);
        assert!(is_day("2026-12-04") && !is_day("2026-1-04") && !is_day("2026/12/04"));
    }

    #[test]
    fn bad_fields_read_as_none() {
        let s = Seats::from_json(&json!({"seats": ["a", 3, "", "a", "b"], "honor": 5, "lead": "", "seen": {"a": "x", "b": 4}}));
        assert_eq!((s.seats.clone(), s.honor.clone(), s.lead.clone()), (v(&["a", "b"]), None, None));
        assert_eq!(s.seen.len(), 1);
        assert_eq!(Seats::from_json(&json!(null)), Seats::default());
        assert_eq!(Seats::from_json(&s.to_json()), s);
    }
}
