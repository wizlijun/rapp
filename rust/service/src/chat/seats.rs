//! Where each Host sits, who sits at the seat of honor, who takes up what is said to everyone, and when the owner last saw
//! each one's chat (round-table spec 2026-12-22 §5.1, §7.3, §8; plan R1, R7). One document: the center service's prefs
//! document `chat` when there is one, else a file of this device.

use serde_json::{json, Value};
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
}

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
        Seats { seats, honor: one("honor"), lead: one("lead"), gone: ids(&v["gone"]), seen }
    }

    pub fn to_json(&self) -> Value {
        json!({"v": 1, "seats": self.seats, "honor": self.honor, "lead": self.lead, "gone": self.gone, "seen": self.seen})
    }

    /// With a seat, furthest, for each of `on_duty` (devices whose Host is on) that has none and was not taken away; and
    /// whether that changed anything. Nobody else moves.
    pub fn with_hosts(mut self, on_duty: &[String]) -> (Seats, bool) {
        let mut changed = false;
        for d in on_duty {
            if self.seats.len() < MAX_SEATS && !self.seats.contains(d) && !self.gone.contains(d) {
                self.seats.push(d.clone());
                changed = true;
            }
        }
        (self, changed)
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
        Ok(self)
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

    #[test]
    fn bad_fields_read_as_none() {
        let s = Seats::from_json(&json!({"seats": ["a", 3, "", "a", "b"], "honor": 5, "lead": "", "seen": {"a": "x", "b": 4}}));
        assert_eq!((s.seats.clone(), s.honor.clone(), s.lead.clone()), (v(&["a", "b"]), None, None));
        assert_eq!(s.seen.len(), 1);
        assert_eq!(Seats::from_json(&json!(null)), Seats::default());
        assert_eq!(Seats::from_json(&s.to_json()), s);
    }
}
