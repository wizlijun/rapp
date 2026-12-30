//! The Host's patrol (spec 2026-12-10-rapp-host-cli-design.md): the rules in `rapp-host.json`, the state in
//! `.rapp-host/`, and one round of looking at the terminals, `ASK.md` and the rule files. The terminal list and the
//! sending are the caller's: `rapp host` goes through the local IPC, the Host component asks in-process.

pub mod attend;
pub mod boot;
pub mod config;
pub mod cron;
pub mod decide;
pub mod edit;
pub mod face;
pub mod install;
pub mod jsonc;
pub mod names;
pub mod onboard;
pub mod people;
pub mod ledger;
pub mod lessons;
pub mod models;
pub mod profile;
pub mod rename;
pub mod round;
pub mod rules;
pub mod scaffold;
pub mod scope;
pub mod sent;
pub mod soul;
pub mod summary;
pub mod store;
pub mod terms;
pub mod time;
pub mod pic;
pub mod tools;
pub mod wear;
pub mod rtset;

pub use config::Config;
pub use round::{Emit, Outcome, Patrol, Round};
pub use terms::Row;
pub use time::Now;

/// What the Host is woken with starts so.
pub const WAKE_PREFIX: &str = "巡检：";
/// The longest wake line, in bytes: what rapp-term takes in one reply.
pub const WAKE_MAX: usize = 3000;

/// The line the Host is woken with: the reasons after [`WAKE_PREFIX`], without control characters, in at most
/// [`WAKE_MAX`] bytes; and how many reasons it carries. Those that do not fit wait for the next line; a first one too
/// long alone is cut at a character boundary.
pub fn wake_line(reasons: &[String]) -> (String, usize) {
    let clean = |s: &str| s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    let mut line = WAKE_PREFIX.to_string();
    let mut n = 0;
    for r in reasons {
        let r = clean(r);
        let sep = if n == 0 { "" } else { "；" };
        if line.len() + sep.len() + r.len() > WAKE_MAX {
            if n == 0 {
                return (cut(&format!("{line}{r}"), WAKE_MAX), 1);
            }
            break;
        }
        line += sep;
        line += &r;
        n += 1;
    }
    (line, n)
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
        assert_eq!(wake_line(&["a".into(), "b\nc".into()]), ("巡检：a；b c".to_string(), 2));
        let (long, n) = wake_line(&["中".repeat(2000), "b".into()]);
        assert!(long.len() <= WAKE_MAX && n == 1, "{}", long.len());
        assert!(long.ends_with('…') && long.starts_with(WAKE_PREFIX));
        // Those that do not fit are left for the next line, whole.
        let (line, n) = wake_line(&["中".repeat(900), "文".repeat(200), "x".into()]);
        assert_eq!(n, 1, "{line}");
        assert!(!line.contains('…'));
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("中文字", 7), "中…");
    }
}
