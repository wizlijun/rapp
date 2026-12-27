//! Which conversation the program of a terminal is in (`convo` in its snapshot), as far as what it was told shows: the handle
//! on the command line that started it, a name the user gave it, and what may have changed it since. When something is not
//! seen, it is not trusted any more: taking up the wrong conversation, and saying nothing of it, is worse than the last one.

use super::{resume, saved};

/// The handle as it is now.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Now {
    /// None when it is not known, or not to be trusted.
    pub known: Option<saved::Convo>,
    /// The user named the conversation: a tag of ours is not to be put over that.
    pub no_tag: bool,
}

/// Follows the handle from what the timeline is told: the commands the shell runs, the texts sent to the program, and keys.
pub struct Track {
    /// The program of the command that runs.
    prog: Option<String>,
    /// The conversation by its id, and by a name; the id goes first.
    id: Option<saved::Convo>,
    tag: Option<saved::Convo>,
    no_tag: bool,
}

impl Track {
    /// `start`: the handle the terminal was taken up with, if any.
    pub fn new(start: Option<saved::Convo>) -> Track {
        let mut t = Track { prog: start.as_ref().map(|c| c.prog.clone()), id: None, tag: None, no_tag: false };
        t.take(start);
        t
    }

    /// The shell runs the command line `raw`: a new program, in the conversation its words name, if any.
    pub fn cmd(&mut self, raw: &str) {
        let (_, found) = resume::split_convo(raw);
        self.prog = saved::clean_cmd(raw).1;
        // The last conversation there may be the one the user named.
        let goes_on = found.is_none()
            && self.prog.as_deref().is_some_and(|p| resume::rename_of(p).is_some())
            && raw.split_whitespace().skip(1).any(|w| matches!(w, "-c" | "--continue" | "--last"));
        (self.id, self.tag, self.no_tag) = (None, None, self.no_tag && goes_on);
        self.take(found);
    }

    /// The text `t` is sent to the program.
    pub fn text(&mut self, t: &str) {
        if resume::starts_over(t) {
            (self.id, self.tag, self.no_tag) = (None, None, false);
            return;
        }
        let Some(name) = t.trim().strip_prefix("/rename").filter(|n| n.is_empty() || n.starts_with(char::is_whitespace)) else { return };
        // Not ours over the user's, whatever it is.
        self.no_tag = true;
        let name = name.trim();
        let prog = self.prog.clone().filter(|p| resume::rename_of(p).is_some());
        self.tag = prog.filter(|_| resume::tag_ok(name)).map(|prog| saved::Convo { prog, how: "tag".into(), value: name.into() });
    }

    /// The program showed the conversation `c` it is in (dsh-tui, at its start): that one, when it is the program that runs.
    pub fn seen(&mut self, c: saved::Convo) {
        if self.prog.as_deref() == Some(c.prog.as_str()) {
            self.take(Some(c));
        }
    }

    /// Something was typed, which is not seen, while the program had the status `state`. Only an answer to a question is
    /// nothing else.
    pub fn keys(&mut self, state: Option<&str>) {
        if state != Some("blocked") {
            self.blind();
        }
    }

    /// A name rApp sent did not take: nothing is known, and rApp may name it again.
    pub fn untag(&mut self) {
        (self.id, self.tag, self.no_tag) = (None, None, false);
    }

    /// What it was told may not be all there was.
    pub fn blind(&mut self) {
        (self.id, self.tag) = (None, None);
    }

    pub fn now(&self) -> Now {
        Now { known: self.id.clone().or_else(|| self.tag.clone()), no_tag: self.no_tag }
    }

    fn take(&mut self, c: Option<saved::Convo>) {
        match c {
            Some(c) if c.how == "id" => self.id = Some(c),
            Some(c) => self.tag = Some(c),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const U: &str = "22c8464d-35c8-454b-9bfe-739267c093a4";
    const V: &str = "840e4324-7753-4eab-b579-eace2a6fa6fb";

    fn id(v: &str) -> Option<saved::Convo> {
        Some(saved::Convo { prog: "claude".into(), how: "id".into(), value: v.into() })
    }

    fn tag(v: &str) -> Option<saved::Convo> {
        Some(saved::Convo { prog: "claude".into(), how: "tag".into(), value: v.into() })
    }

    fn now(known: Option<saved::Convo>, no_tag: bool) -> Now {
        Now { known, no_tag }
    }

    #[test]
    fn an_id_holds_until_a_new_conversation() {
        let mut t = Track::new(None);
        assert_eq!(t.now(), Now::default());
        t.cmd(&format!("claude --session-id {U}"));
        assert_eq!(t.now(), now(id(U), false));
        t.text("修崩溃");
        assert_eq!(t.now(), now(id(U), false));
        t.text("/clear");
        assert_eq!(t.now(), Now::default());
        t.cmd(&format!("claude --session-id {V}"));
        assert_eq!(t.now(), now(id(V), false));
    }

    #[test]
    fn what_dsh_tui_shows_counts_for_dsh_tui_only() {
        let seen = saved::Convo { prog: "dsh-tui".into(), how: "id".into(), value: format!("session-{U}") };
        let mut t = Track::new(None);
        t.cmd("dsh-tui");
        t.seen(seen.clone());
        assert_eq!(t.now(), now(Some(seen.clone()), false));
        t.text("/new");
        assert_eq!(t.now(), Now::default());
        // Another program in front: not its conversation.
        let mut t = Track::new(None);
        t.cmd("claude");
        t.seen(seen);
        assert_eq!(t.now(), Now::default());
    }

    #[test]
    fn each_that_starts_over_voids_it() {
        for word in ["/clear", "/resume", "/new", "/sessions", "/continue"] {
            let mut t = Track::new(None);
            t.cmd(&format!("claude --model haiku --session-id {U}"));
            t.text(&format!("{word} now"));
            assert_eq!(t.now(), Now::default(), "{word}");
        }
        // Only as the first word.
        let mut t = Track::new(id(U));
        t.text("what does /clear do");
        assert_eq!(t.now(), now(id(U), false));
    }

    #[test]
    fn keys_outside_a_question_void_it() {
        for state in [Some("done"), Some("idle"), Some("working"), Some("error"), None] {
            let mut t = Track::new(id(U));
            t.keys(state);
            assert_eq!(t.now(), Now::default(), "{state:?}");
        }
        let mut t = Track::new(id(U));
        t.keys(Some("blocked"));
        assert_eq!(t.now(), now(id(U), false));
    }

    #[test]
    fn the_users_own_name() {
        let mut t = Track::new(None);
        t.cmd("claude --model haiku");
        assert_eq!(t.now(), Now::default());
        t.text("/rename mine");
        assert_eq!(t.now(), now(tag("mine"), true));
        t.text("/rename 修 bug 的那次");
        assert_eq!(t.now(), now(tag("修 bug 的那次"), true));
        // The id goes first.
        let mut t = Track::new(None);
        t.cmd(&format!("claude --session-id {U}"));
        t.text("/rename mine");
        assert_eq!(t.now(), now(id(U), true));
        // One that cannot be typed, or none, is no tag; ours is not to be put over it either.
        for said in ["/rename", "/rename -x", "/rename  ", "/rename a\nb"] {
            let mut t = Track::new(None);
            t.cmd("claude");
            t.text("/rename mine");
            t.text(said);
            assert_eq!(t.now(), now(None, true), "{said:?}");
        }
        // Not another command that only begins like it.
        let mut t = Track::new(None);
        t.cmd("claude");
        t.text("/renamed x");
        assert_eq!(t.now(), Now::default());
        // A new conversation has no name of the user's.
        let mut t = Track::new(None);
        t.cmd("claude");
        t.text("/rename mine");
        t.text("/clear");
        assert_eq!(t.now(), Now::default());
        // A key may have been anything: the name is not trusted, but it may be there still.
        t.text("/rename mine");
        t.keys(Some("done"));
        assert_eq!(t.now(), now(None, true));
        // A program that names none of its conversations has no tag.
        let mut t = Track::new(None);
        t.cmd("opencode ~/p");
        t.text("/rename mine");
        assert_eq!(t.now(), now(None, true));
        let mut t = Track::new(None);
        t.cmd("codex -a on-request");
        t.text("/rename mine");
        assert_eq!(t.now(), now(Some(saved::Convo { prog: "codex".into(), how: "tag".into(), value: "mine".into() }), true));
    }

    #[test]
    fn going_on_with_the_last_one_keeps_the_users_name() {
        for goes_on in ["claude -c", "claude --continue --model haiku", "codex resume --last"] {
            let mut t = Track::new(None);
            t.cmd("claude");
            t.text("/rename mine");
            t.cmd(goes_on);
            assert_eq!(t.now(), now(None, true), "{goes_on}");
        }
        // Not a new one, nor one by its handle, nor another program.
        for other in ["claude", "claude --resume rapp-x", "npm test -c", "opencode --continue"] {
            let mut t = Track::new(None);
            t.cmd("claude");
            t.text("/rename mine");
            t.cmd(other);
            assert!(!t.now().no_tag, "{other}");
        }
    }

    /// The handle of a program started behind variables, and `env`.
    #[test]
    fn behind_variables() {
        let mut t = Track::new(None);
        t.cmd(&format!("FOO=1 claude --session-id {U}"));
        assert_eq!(t.now(), now(id(U), false));
        t.cmd(&format!("env XDG_DATA_HOME=/x claude --model haiku --resume {V}"));
        assert_eq!(t.now(), now(id(V), false));
        t.cmd("env -i claude --resume mine");
        assert_eq!(t.now(), Now::default());
    }

    #[test]
    fn blind_forgets() {
        let mut t = Track::new(None);
        t.cmd("claude");
        t.text("/rename mine");
        t.blind();
        assert_eq!(t.now(), now(None, true));
        let mut t = Track::new(id(U));
        t.blind();
        assert_eq!(t.now(), Now::default());
    }

    #[test]
    fn another_command_ends_it() {
        let mut t = Track::new(None);
        t.cmd(&format!("claude --session-id {U}"));
        t.text("/rename mine");
        t.cmd("npm test");
        assert_eq!(t.now(), Now::default());
        // So does the same program started without a handle.
        t.cmd(&format!("claude --session-id {U}"));
        t.cmd("claude");
        assert_eq!(t.now(), Now::default());
        // One started with a tag has that.
        t.cmd("claude --resume mine");
        assert_eq!(t.now(), now(tag("mine"), false));
    }

    #[test]
    fn a_resumed_one_is_kept() {
        let mut t = Track::new(id(U));
        assert_eq!(t.now(), now(id(U), false));
        t.cmd(&format!("claude --resume {U}"));
        assert_eq!(t.now(), now(id(U), false));
        // A tag the same.
        let mut t = Track::new(tag("rapp-1796734500T00"));
        assert_eq!(t.now(), now(tag("rapp-1796734500T00"), false));
        t.text("/rename other");
        assert_eq!(t.now(), now(tag("other"), true));
    }
}
