//! Hosts whose A asked for its password (spec §5.5 「需要密码」), with a login generation per host so
//! that a refusal heard on a hello sent before a login cannot come back after it.

use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Refusals {
    /// id → A's refusal (`password required`, `bad password`, `password changed`).
    need: HashMap<String, String>,
    /// id → its login generation, bumped by each login that got in (`logged_in`).
    generation: HashMap<String, u64>,
    /// Added to every host's generation; bumped when the home changes (`clear`).
    base: u64,
}

/// What a call changed, for presence: whether the host's refusal was set, changed or cleared.
pub(crate) type Changed = bool;

impl Refusals {
    /// `id`'s generation now: a hello captures it at its start and hands it back to `heard`.
    pub(crate) fn generation(&self, id: &str) -> u64 {
        self.base + self.generation.get(id).copied().unwrap_or(0)
    }

    /// The refusal stored for `id`.
    pub(crate) fn get(&self, id: &str) -> Option<&String> {
        self.need.get(id)
    }

    /// A hello to `id` started at generation `since` came to `refused` (None: a welcome). A welcome
    /// always clears; a refusal is dropped when a login got in after the hello started.
    pub(crate) fn heard(&mut self, id: &str, since: u64, refused: Option<&str>) -> Changed {
        match refused {
            None => self.need.remove(id).is_some(),
            Some(_) if self.generation(id) != since => false,
            Some(e) => self.need.insert(id.to_string(), e.to_string()).as_deref() != Some(e),
        }
    }

    /// A told `id`'s connection its password changed (not a hello: it holds whatever the generation).
    pub(crate) fn kicked(&mut self, id: &str, why: &str) -> Changed {
        self.need.insert(id.to_string(), why.to_string()).as_deref() != Some(why)
    }

    /// The home changed: every refusal goes (and no hello sent before counts).
    pub(crate) fn clear(&mut self) {
        self.need.clear();
        self.base += 1;
    }

    /// `id` was removed: its refusal goes, and no hello sent to it before counts.
    pub(crate) fn forget(&mut self, id: &str) {
        self.logged_in(id);
    }

    /// A login to `id` got in: its refusal is cleared, and hellos sent before it no longer count.
    pub(crate) fn logged_in(&mut self, id: &str) -> Changed {
        *self.generation.entry(id.to_string()).or_insert(0) += 1;
        self.need.remove(id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::Refusals;

    const REQUIRED: &str = "password required";

    #[test]
    fn a_hello_sent_before_a_login_cannot_bring_its_refusal_back() {
        let mut r = Refusals::default();
        let before = r.generation("a");
        assert!(r.heard("a", before, Some(REQUIRED)));
        // A second hello sent before the login...
        let stale = r.generation("a");
        assert!(r.logged_in("a"));
        assert_eq!(r.get("a"), None);
        // ...answered after it: ignored.
        assert!(!r.heard("a", stale, Some(REQUIRED)));
        assert_eq!(r.get("a"), None);
        // A hello sent after the login still counts, and a welcome always clears.
        let after = r.generation("a");
        assert!(r.heard("a", after, Some("bad password")));
        assert_eq!(r.get("a").map(String::as_str), Some("bad password"));
        assert!(r.heard("a", stale, None));
        assert_eq!(r.get("a"), None);
    }

    #[test]
    fn changes_are_told_apart_from_repeats() {
        let mut r = Refusals::default();
        assert!(r.heard("a", 0, Some(REQUIRED)));
        assert!(!r.heard("a", 0, Some(REQUIRED)), "the same refusal again changes nothing");
        assert!(r.kicked("b", "password changed"));
        assert!(!r.kicked("b", "password changed"));
        assert!(!r.heard("c", 0, None), "nothing to clear");
        assert!(!r.logged_in("c"));
        // Other hosts keep their own generation.
        assert_eq!((r.generation("c"), r.generation("a")), (1, 0));
    }
}
