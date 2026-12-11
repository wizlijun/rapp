//! Whether the Host's own AI tool wants to be signed in again (Host relogin, host-component spec, AI 工具要重新登录): read off the bottom
//! of its terminal's screen. The Host cannot do that itself, nor work at all until it is done, so the component says so
//! (status and one `ask`) and takes it back once the screen shows it no more.
//!
//! The words are each tool's own, as found on 2026-12-11 (a run without a sign-in, and the program's strings): Claude
//! Code 2.1.345, Codex 0.172.0, Antigravity (agy) of that day, OpenCode 2.4.5. A program not in the table is not read.

use crate::components::Why;
use rapp_term::pty::fg::prog_name;

/// What the user is to do: the tool's name on screen, the command that signs it in, and another way if there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    pub tool: &'static str,
    pub cmd: &'static str,
    pub or: Option<&'static str>,
}

/// One tool: its program, what it is to do, and how its own error looks on screen.
struct Tool {
    program: &'static str,
    need: Need,
    /// What a row of the tool's own error begins with, before the words; "" when nothing.
    marks: &'static [&'static str],
    /// What the error begins with, right after the mark.
    starts: &'static [&'static str],
    /// One of these is in the error (its row and the rows it wraps into), when any are given: the tool's way to sign in.
    ways: &'static [&'static str],
    /// A row the tool begins its own answer with: an error above one is older than what the Host said since.
    said: Option<&'static str>,
}

const TOOLS: [Tool; 4] = [
    Tool {
        program: "claude",
        need: Need { tool: "Claude Code", cmd: "claude auth login", or: Some("/login") },
        // Under the line sent: "  ⎿  Not logged in · Please run /login" (a run without a sign-in); the others are the
        // program's own words of 2.1.345 that end in a sign-in.
        marks: &["⎿"],
        starts: &[
            "Not logged in",
            "Invalid API key",
            "OAuth token revoked",
            "OAuth token has expired",
            "OAuth refresh token is no longer valid",
            "Login expired",
            "API Error: 401",
            "Failed to authenticate",
            "Your sign-in ended",
            "Your sign-in wasn't accepted",
            "Your session has expired",
            "Your login has expired",
            "Please run /login",
        ],
        ways: &["/login", "log in again", "claude auth login"],
        said: Some("⏺"),
    },
    Tool {
        program: "codex",
        need: Need { tool: "Codex", cmd: "codex login", or: None },
        // Its errors are rows that begin with ■: without a sign-in, "unexpected status 401 Unauthorized: Missing bearer
        // or basic authentication in header" (a run of 0.172.0); a refresh token that expired, was used or was revoked
        // "Your access token could not be refreshed … sign in again". Its first screen without one says the last.
        marks: &["■", "ERROR:", "Error:", ""],
        starts: &["unexpected status 401 Unauthorized", "Your access token could not be refreshed", "Sign in with ChatGPT to use Codex"],
        ways: &["Missing bearer or basic authentication", "sign in again", "codex login", "Sign in with ChatGPT to use Codex"],
        said: None,
    },
    Tool {
        program: "opencode",
        need: Need { tool: "OpenCode", cmd: "opencode auth login", or: None },
        marks: &["Error:", "┃", "│", ""],
        starts: &["Sign in again to keep using", "Your session has expired. Please reauthenticate", "Claude Code is not logged in"],
        ways: &[],
        said: None,
    },
    Tool {
        program: "agy",
        need: Need { tool: "Antigravity", cmd: "agy login", or: None },
        marks: &["Error:", "error:", "✗", "⚠", ""],
        starts: &[
            "Welcome back! You are currently not signed in",
            "You are currently not signed in",
            "not signed in; run",
            "not signed in (",
            "stored CLI credentials are expired or revoked",
            "authentication expired; please sign in again",
            "OAuth session expired or revoked",
        ],
        ways: &[],
        said: None,
    },
];

/// How many of the screen's last rows that are not empty are read: the error sits just above the input box and what is
/// under it. What is higher up is older, and may be what the Host read off another terminal.
pub const ROWS: usize = 10;

/// Whether the screen of `program` is read at all.
pub fn watched(program: &str) -> bool {
    let program = prog_name(program);
    TOOLS.iter().any(|t| t.program.eq_ignore_ascii_case(&program))
}

/// What the status says while the Host waits for `n`.
pub fn why(n: Need) -> Why {
    Why::with_fix(format!("Host 用的 {} 要重新登录", n.tool), how(n))
}

/// What the user is told, once: on the phone, of the device `device` (empty: none known).
pub fn ask_text(device: &str, n: Need) -> String {
    let tool = n.tool;
    match device {
        "" => format!("Host 用的 {tool} 要重新登录，Host 自己登录不了。在 Host 所在的电脑上{}。", how(n)),
        d => format!("{d} 上的 Host 用的 {tool} 要重新登录，Host 自己登录不了。在{d} 上{}。", how(n)),
    }
}

/// What to do, in words.
fn how(n: Need) -> String {
    match n.or {
        Some(or) => format!("运行 {}，或者在 Host 的终端里输入 {or}", n.cmd),
        None => format!("运行 {}", n.cmd),
    }
}

/// How many rows after its first an error may run on into.
const WRAPS: usize = 3;

/// What `program` (the first word of the Host's start command) wants, from the screen `text` (rows split by `\n`): a row
/// among the last `ROWS` that are not empty begins with the tool's mark and its words (the rows it wraps into read
/// with it), names the way to sign in, and the tool has not answered since.
pub fn need(program: &str, text: &str) -> Option<Need> {
    let program = prog_name(program);
    let tool = TOOLS.iter().find(|t| t.program.eq_ignore_ascii_case(&program))?;
    let rows: Vec<&str> = text.split('\n').map(str::trim).filter(|r| !r.is_empty()).collect();
    let marked = |r: &str| tool.marks.iter().any(|m| !m.is_empty() && r.starts_with(m)) || tool.said.is_some_and(|s| r.starts_with(s));
    let from = rows.len().saturating_sub(ROWS);
    (from..rows.len()).find_map(|i| {
        if tool.said.is_some_and(|s| rows[i + 1..].iter().any(|r| r.starts_with(s))) {
            return None;
        }
        let rest = tool.marks.iter().find_map(|m| rows[i].strip_prefix(m))?;
        // The rows it wraps into: up to the next that begins one of the tool's own.
        let more = rows[i + 1..].iter().take(WRAPS).take_while(|r| !marked(r));
        let error = squeeze(&std::iter::once(rest).chain(more.copied()).collect::<String>());
        let begins = tool.starts.iter().any(|w| error.starts_with(&squeeze(w)));
        let way = tool.ways.is_empty() || tool.ways.iter().any(|w| error.contains(&squeeze(w)));
        (begins && way).then_some(tool.need)
    })
}

/// `s` in lower case, with nothing blank in it: a word broken where a row ended is whole again. Only ever compared from
/// the start of a row, so words of other sentences do not run into each other.
fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// What the looks at the screen found, one after another: two that agree are needed to change it, so that one screen
/// that was just being drawn says nothing.
#[derive(Debug, Default)]
pub struct Watch {
    /// None until two looks agreed.
    now: Option<Option<Need>>,
    /// What the last looks that found one found, and how many in a row.
    last: Option<Need>,
    hits: u8,
    misses: u8,
}

impl Watch {
    /// Takes in a look: `None` when there was none (no Host terminal, the Host at work, the screen not read).
    pub fn look(&mut self, seen: Option<Option<Need>>) {
        match seen {
            None => {}
            Some(None) => {
                self.hits = 0;
                self.misses = self.misses.saturating_add(1);
                if self.misses >= 2 {
                    self.now = Some(None);
                }
            }
            Some(Some(n)) => {
                self.misses = 0;
                // Another tool's, after new settings, starts again.
                self.hits = if self.last == Some(n) { self.hits.saturating_add(1) } else { 1 };
                self.last = Some(n);
                if self.hits >= 2 {
                    self.now = Some(Some(n));
                }
            }
        }
    }

    /// A program whose screen is not read: nothing is waited for, at once.
    pub fn none(&mut self) {
        (self.now, self.last, self.hits, self.misses) = (Some(None), None, 0, 0);
    }

    /// The sign-in the Host waits for, as far as the looks tell; None while they have not told yet.
    pub fn now(&self) -> Option<Option<Need>> {
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen of Claude Code 2.1.345 after a line was sent to it without a sign-in.
    fn claude_screen(error: &str) -> String {
        claude_with(&[&format!("  ⎿  {error}")])
    }

    /// Claude Code's screen: what is above the input box is `last`, after a line that was sent.
    fn claude_with(last: &[&str]) -> String {
        let rule = "─".repeat(60);
        let mut rows = vec!["⏺ 巡检由 rApp 在跑，这轮没有要你处理的事。", "", "> 巡检：ASK.md 第 1 条（一）有了答复：好"];
        rows.extend_from_slice(last);
        rows.extend_from_slice(&["", &rule, "❯ ", &rule, "  ⏵⏵ auto mode on"]);
        rows.join("\n")
    }

    #[test]
    fn each_tool_is_read_in_its_own_words() {
        let claude = need("claude", &claude_screen("Not logged in · Please run /login")).unwrap();
        assert_eq!((claude.tool, claude.cmd, claude.or), ("Claude Code", "claude auth login", Some("/login")));
        for e in [
            "OAuth token revoked · Please run /login",
            "Invalid API key · Please run /login",
            "Login expired · Please run /login",
            "Your sign-in ended. Run /login.",
            "Your sign-in wasn't accepted. Run /login, then try again.",
            "OAuth refresh token is no longer valid; run /login to re-authenticate",
            "Failed to authenticate: OAuth token revoked. Please log in again or contact your administrator.",
            "Your session has expired. Please run /login to sign in again.",
            "Your login has expired. Run /login.",
            "Please run /login · API Error: 401",
        ] {
            assert_eq!(need("claude", &claude_screen(e)), Some(claude), "{e}");
        }
        // An error that runs over three rows, the way to sign in in its last.
        let long = claude_with(&[
            "  ⎿  API Error: 401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\"message\":\"OAuth",
            "     token has expired. Please obtain a new token or refresh your existing",
            "     token.\"}} · Please run /login",
        ]);
        assert_eq!(need("claude", &long), Some(claude));
        // As a path, and in any case (Windows).
        assert_eq!(need("/Users/u/.local/bin/claude", &claude_screen("Not logged in · Please run /login")), Some(claude));
        assert_eq!(need("Claude.exe", &claude_screen("Not logged in · Please run /login")), Some(claude));

        let codex = "■ unexpected status 401 Unauthorized: Missing bearer or basic authentication in header, url: https://api.openai.com/v1/responses";
        let n = need("codex", codex).unwrap();
        assert_eq!((n.tool, n.cmd, n.or), ("Codex", "codex login", None));
        let refresh = "■ Your access token could not be refreshed because your refresh token has expired. Please log out and sign in again.";
        assert_eq!(need("codex", refresh), Some(n));
        assert_eq!(need("codex", "  Sign in with ChatGPT to use Codex as part of your paid plan"), Some(n));

        let agy = need("agy", "Welcome back! You are currently not signed in.").unwrap();
        assert_eq!((agy.tool, agy.cmd), ("Antigravity", "agy login"));
        assert_eq!(need("agy", "Error: stored CLI credentials are expired or revoked; run `agy login` to sign in again"), Some(agy));
        assert_eq!(need("agy", "authentication expired; please sign in again"), Some(agy));

        let oc = need("opencode", "Error: Sign in again to keep using your ChatGPT plan.").unwrap();
        assert_eq!((oc.tool, oc.cmd), ("OpenCode", "opencode auth login"));
        assert_eq!(need("opencode", "Your session has expired. Please reauthenticate."), Some(oc));
    }

    #[test]
    fn words_broken_over_rows_are_still_read() {
        // A TUI wraps at a space, a raw line anywhere.
        let text = "■ Your access token could not be refreshed because your refresh token has expired. Please log out and sign i\nn again.\n› \n  ? for shortcuts";
        assert!(need("codex", text).is_some());
        let text = "■ Your access token could not be refreshed. Please log out and\n  sign in again.";
        assert!(need("codex", text).is_some());
        let text = claude_with(&["  ⎿  Not logged in · Please run", "     /login"]);
        assert!(need("claude", &text).is_some());
    }

    /// What the Host does every day must not read as its own sign-in.
    #[test]
    fn the_hosts_own_work_is_not_read_as_a_sign_in() {
        // `gh auth status` without a sign-in, the Host stopped right after it, and with its words after.
        let gh = ["⏺ Bash(gh auth status)", "  ⎿  You are not logged into any GitHub hosts. To log in, run: gh auth login"];
        assert_eq!(need("claude", &claude_with(&gh)), None);
        let gh = ["⏺ Bash(gh auth status)", "  ⎿  github.com", "       X Not logged in to github.com", "⏺ gh 没登录，先不发。"];
        assert_eq!(need("claude", &claude_with(&gh)), None);
        // A 小弟's screen read, then the Host's words, which quote it.
        let crew = [
            "⏺ Bash(rapp term read 3)",
            "  ⎿  Not logged in · Please run /login",
            "     … +12 lines (ctrl+o to expand)",
            "⏺ 小弟 build 停了，屏幕上写着：",
            "  Not logged in · Please run /login",
            "  已写进 ASK.md，请东家运行 claude auth login。",
        ];
        assert_eq!(need("claude", &claude_with(&crew)), None);
        // An API's words in some output, the Host's quote at the start of its own row.
        assert_eq!(need("claude", &claude_with(&["  ⎿  {\"error\": \"Invalid API key\"}"])), None);
        assert_eq!(need("claude", &claude_with(&["⏺ Invalid API key · Please run /login 是小弟的报错"])), None);
        assert_eq!(need("claude", &claude_with(&["  Not logged in · Please run /login"])), None);
        // What the user typed into the box.
        let typed = format!("> 巡检\n  ⎿  好\n{}\n❯ Not logged in · Please run /login\n{}", "─".repeat(60), "─".repeat(60));
        assert_eq!(need("claude", &typed), None);
        // Codex quoting, and words of another kind.
        assert_eq!(need("codex", "• 小弟要登录：Please log out and sign in again."), None);
        assert_eq!(need("codex", "  Please log out and sign in again."), None);
        assert_eq!(need("opencode", "I will ask the owner to sign in again."), None);
    }

    #[test]
    fn only_the_bottom_rows_and_only_the_tools_own_words_count() {
        // The error higher up, with the Host's later work under it.
        let mut rows = vec!["  ⎿  Not logged in · Please run /login".to_string()];
        rows.extend((0..ROWS).map(|i| format!("     第 {i} 行")));
        assert_eq!(need("claude", &rows.join("\n")), None);
        // Empty rows do not count.
        let text = format!("  ⎿  Not logged in · Please run /login{}", "\n".repeat(30));
        assert!(need("claude", &text).is_some());
        // Another tool's words, a program not in the table, a screen with nothing of the kind.
        assert_eq!(need("codex", &claude_screen("Not logged in · Please run /login")), None);
        assert_eq!(need("claude", "■ Please log out and sign in again."), None);
        assert_eq!(need("gemini", &claude_screen("Not logged in · Please run /login")), None);
        assert_eq!(need("bash", &claude_screen("Not logged in · Please run /login")), None);
        assert_eq!(need("claude", &claude_screen("小弟 build 要重新登录，已写进 ASK.md：运行 codex login")), None);
        // Claude Code's words without the way to sign in.
        assert_eq!(need("claude", &claude_screen("Not logged in to github.com")), None);
        assert_eq!(need("claude", ""), None);
    }

    #[test]
    fn two_looks_that_agree_change_it() {
        let n = need("claude", &claude_screen("Not logged in · Please run /login"));
        assert!(n.is_some());
        let mut w = Watch::default();
        w.look(Some(n));
        assert_eq!(w.now(), None, "one look");
        // A look that did not happen does not break the two up.
        w.look(None);
        w.look(Some(n));
        assert_eq!(w.now(), Some(n));
        w.look(Some(None));
        assert_eq!(w.now(), Some(n), "one look without it");
        w.look(Some(n));
        w.look(Some(None));
        w.look(None);
        assert_eq!(w.now(), Some(n));
        w.look(Some(None));
        assert_eq!(w.now(), Some(None), "two in a row");
        // Another tool's (new settings): two again.
        let c = need("codex", "■ Your access token could not be refreshed. Please log out and sign in again.");
        assert!(c.is_some());
        w.look(Some(n));
        w.look(Some(c));
        assert_eq!(w.now(), Some(None));
        w.look(Some(c));
        assert_eq!(w.now(), Some(c));
        // A program that is not read: at once.
        w.none();
        assert_eq!(w.now(), Some(None));
        // Nothing known yet until two looks agree.
        let mut w = Watch::default();
        w.look(Some(None));
        assert_eq!(w.now(), None);
        w.look(Some(None));
        assert_eq!(w.now(), Some(None));
    }

    #[test]
    fn what_the_user_reads() {
        let n = need("claude", "  ⎿  Not logged in · Please run /login").unwrap();
        assert!(watched("claude") && watched("/opt/bin/AGY") && !watched("bash") && !watched("gemini"));
        assert_eq!(why(n), Why::with_fix("Host 用的 Claude Code 要重新登录", "运行 claude auth login，或者在 Host 的终端里输入 /login"));
        assert_eq!(
            ask_text("书房 Mac", n),
            "书房 Mac 上的 Host 用的 Claude Code 要重新登录，Host 自己登录不了。在书房 Mac 上运行 claude auth login，或者在 Host 的终端里输入 /login。"
        );
        let c = need("codex", "■ Your access token could not be refreshed because you have since logged out or signed in to another account. Please sign in again.").unwrap();
        assert_eq!(ask_text("", c), "Host 用的 Codex 要重新登录，Host 自己登录不了。在 Host 所在的电脑上运行 codex login。");
    }
}
