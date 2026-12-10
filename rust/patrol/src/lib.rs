//! The Host's patrol (spec 2026-12-10-rapp-host-cli-design.md): the rules in `rapp-host.json`, the state in
//! `.rapp-host/`, and one round of looking at the terminals, `等你定.md` and the rule files. The terminal list and the
//! sending are the caller's: `rapp host` goes through the local IPC, the Host component asks in-process.

pub mod config;
pub mod decide;
pub mod install;
pub mod round;
pub mod rules;
pub mod sent;
pub mod store;
pub mod terms;
pub mod time;

pub use config::Config;
pub use round::{Emit, Outcome, Patrol, Round};
pub use terms::Row;
pub use time::Now;

/// What the Host is woken with starts so.
pub const WAKE_PREFIX: &str = "巡检：";
/// The longest wake line, in bytes: what rapp-term takes in one reply.
pub const WAKE_MAX: usize = 3000;

/// The line the Host is woken with: the reasons after [`WAKE_PREFIX`], cut at a character boundary to [`WAKE_MAX`]
/// bytes, without control characters.
pub fn wake_line(reasons: &[String]) -> String {
    let clean = |s: &str| s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    let line = format!("{WAKE_PREFIX}{}", reasons.iter().map(|r| clean(r)).collect::<Vec<_>>().join("；"));
    cut(&line, WAKE_MAX)
}

/// `s` in at most `max` bytes, ending in "…" when cut.
pub fn cut(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.into();
    }
    let room = max.saturating_sub("…".len());
    let mut end = room;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

/// The first `n` characters of `s`.
pub fn chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_line_cut_at_char_boundary() {
        assert_eq!(wake_line(&["a".into(), "b\nc".into()]), "巡检：a；b c");
        let long = wake_line(&["中".repeat(2000)]);
        assert!(long.len() <= WAKE_MAX, "{}", long.len());
        assert!(long.ends_with('…') && long.starts_with(WAKE_PREFIX));
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("中文字", 7), "中…");
    }
}
