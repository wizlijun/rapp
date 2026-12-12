//! Which clipboard a paste in the remote takes (SF-261212-04): the one copied to last. The rules of the Flutter and
//! Mac clients, for the GTK client. A "mark" counts the changes of this device's clipboard.

use std::time::{Duration, Instant};

/// How long after a copy key the remote may still be answering it.
const ANSWER: Duration = Duration::from_millis(1500);
/// The most text carried with a paste (the hosts' `maxClipText`).
pub const TEXT_LIMIT: usize = 1 << 20;

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Send the paste key alone.
    Key,
    /// Put this device's text there with the paste.
    Push,
    /// Send nothing: a password here.
    Secret,
    /// Send nothing: too much.
    TooLong,
}

/// The last copy the person made in the remote. `text`: none when it is not plain text (an image, a password that was
/// not sent). `mark`: this device's mark once it had been dealt with. `gone`: a program changed the remote since.
struct Remote {
    text: Option<String>,
    mark: Option<u64>,
    gone: bool,
}

#[derive(Default)]
pub struct Gate {
    remote: Option<Remote>,
    copy: Option<(Instant, u64)>,
}

impl Gate {
    /// A copy or cut key went to the remote.
    pub fn copy_key(&mut self, mark: u64, now: Instant) {
        self.copy = Some((now, mark));
    }

    /// The remote's clipboard changed; `by_person`: while a window here was in use. After a copy by the person that
    /// was written here or not, [`Gate::mark`] follows.
    pub fn clip(&mut self, text: Option<&str>, by_person: bool) {
        self.copy = None;
        if by_person {
            self.remote = Some(Remote { text: text.map(Into::into), mark: None, gone: false });
        } else if let Some(r) = &mut self.remote {
            r.gone = true;
        }
    }

    pub fn mark(&mut self, mark: u64) {
        if let Some(r) = self.remote.as_mut().filter(|r| !r.gone && r.mark.is_none()) {
            r.mark = Some(mark);
        }
    }

    /// The remote's copy is still the later one, and is still there or cannot be put back.
    fn remotes(&self, mark: u64) -> bool {
        self.remote.as_ref().is_some_and(|r| r.mark == Some(mark) && !(r.gone && r.text.is_some()))
    }

    /// Whether a paste needs this device's clipboard at all.
    pub fn reads_local(&self, mark: u64, now: Instant) -> bool {
        if self.copy.is_some_and(|(at, m)| m == mark && now.duration_since(at) < ANSWER) {
            return false;
        }
        !self.remotes(mark)
    }

    /// `text`: this device's clipboard as plain text.
    pub fn paste(&self, text: Option<&str>, concealed: bool, mark: u64) -> Step {
        if self.remotes(mark) {
            return Step::Key;
        }
        if concealed {
            return Step::Secret;
        }
        let Some(text) = text.filter(|t| !t.is_empty()) else { return Step::Key };
        if self.remote.as_ref().is_some_and(|r| !r.gone && r.text.as_deref() == Some(text)) {
            return Step::Key;
        }
        if text.len() > TEXT_LIMIT { Step::TooLong } else { Step::Push }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copied(g: &mut Gate, text: Option<&str>, mark: u64) {
        g.clip(text, true);
        g.mark(mark);
    }

    #[test]
    fn what_was_copied_last_is_pasted() {
        let mut g = Gate::default();
        assert_eq!(g.paste(Some("local"), false, 1), Step::Push);
        copied(&mut g, None, 1);
        // An image or a password copied there, however long ago.
        assert!(!g.reads_local(1, Instant::now()));
        assert_eq!(g.paste(Some("old"), false, 1), Step::Key);
        // Then something copied here.
        assert!(g.reads_local(2, Instant::now()));
        assert_eq!(g.paste(Some("newer"), false, 2), Step::Push);
    }

    #[test]
    fn a_text_a_program_replaced_there_is_put_back() {
        let mut g = Gate::default();
        copied(&mut g, Some("A"), 1);
        assert_eq!(g.paste(Some("A"), false, 1), Step::Key);
        g.clip(Some("B"), false);
        g.mark(2);
        assert_eq!(g.paste(Some("A"), false, 1), Step::Push);
    }

    #[test]
    fn a_copy_key_not_answered_yet_is_the_remotes_until_something_is_copied_here() {
        let (mut g, now) = (Gate::default(), Instant::now());
        g.copy_key(1, now);
        assert!(!g.reads_local(1, now));
        assert!(g.reads_local(2, now));
        assert!(g.reads_local(1, now + ANSWER));
    }

    #[test]
    fn a_password_here_and_too_much_are_not_sent() {
        let g = Gate::default();
        assert_eq!(g.paste(Some("pw"), true, 1), Step::Secret);
        assert_eq!(g.paste(Some(&"a".repeat(TEXT_LIMIT + 1)), false, 1), Step::TooLong);
        assert_eq!(g.paste(None, false, 1), Step::Key);
    }
}
