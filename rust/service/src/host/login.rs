//! Whether the Host's own AI tool wants to be signed in again (Host relogin, host-component spec, AI 工具要重新登录): read off the bottom
//! of its terminal's screen. The Host cannot do that itself, nor work at all until it is done, so the component says so
//! (status and one `ask`) and takes it back once the screen shows it no more.
//!
//! The words are each tool's own, as found on 2026-12-11 (a run without a sign-in, and the program's strings): Claude
//! Code 2.1.345, Codex 0.172.0, Antigravity (agy) of that day, OpenCode 2.4.5. A program not in the table is not read.

use crate::components::{Coded, Why};
use rapp_term::pty::fg::prog_name;
use serde_json::json;

/// What the user is to do: the tool's name on screen, the command that signs it in, and another way if there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    pub tool: &'static str,
    pub cmd: &'static str,
    pub or: Option<&'static str>,
    /// The screen is the tool's own sign-in page (a menu): nothing may be typed into it, Return would pick for the user.
    pub menu: bool,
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
    /// What a row of the tool's own sign-in page begins with (no mark): the screen is that page.
    menus: &'static [&'static str],
    /// What a row under the input box says while there is no sign-in (with one of `ways`): only the tool draws there.
    footer: &'static [&'static str],
    /// The tool's own command that says whether it is signed in, read-only: exit 0 yes, 1 no.
    status: Option<&'static [&'static str]>,
}

const TOOLS: [Tool; 5] = [
    Tool {
        program: "claude",
        need: Need { tool: "Claude Code", cmd: "claude auth login", or: Some("/login"), menu: false },
        // Under the line sent: "  ⎿  Not logged in · Please run /login" (a run without a sign-in); the others are the
        // program's own words of 2.1.345 that end in a sign-in. Started without one (2.1.345, onboarding done) it waits
        // at an empty input box with "Not logged in · run /login" under it; /login and a first start show "Select login
        // method:".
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
        menus: &["Select login method"],
        footer: &["Not logged in"],
        status: Some(&["auth", "status"]),
    },
    Tool {
        program: "codex",
        need: Need { tool: "Codex", cmd: "codex login", or: None, menu: false },
        // Its errors are rows that begin with ■: without a sign-in, "unexpected status 401 Unauthorized: Missing bearer
        // or basic authentication in header" (a run of 0.172.0); a refresh token that expired, was used or was revoked
        // "Your access token could not be refreshed … sign in again". Started without one (0.172.0) it shows "Welcome to
        // Codex … Choose how you want to use Codex. > 1. Sign in with ChatGPT … Press enter to continue".
        marks: &["■"],
        starts: &["unexpected status 401 Unauthorized", "Your access token could not be refreshed"],
        ways: &["Missing bearer or basic authentication", "sign in again", "codex login"],
        said: Some("•"),
        menus: &["Choose how you want to use Codex", "Sign in with ChatGPT to use Codex"],
        footer: &[],
        status: Some(&["login", "status"]),
    },
    Tool {
        program: "opencode",
        need: Need { tool: "OpenCode", cmd: "opencode auth login", or: None, menu: false },
        // No command of its own says whether the provider the Host uses is signed in (`opencode auth list` lists all,
        // through the user's background service): the screen only.
        // Only "Error:": "┃" is the bar beside every block of OpenCode's, its own answers too.
        marks: &["Error:"],
        starts: &["Sign in again to keep using", "Your session has expired. Please reauthenticate", "Claude Code is not logged in"],
        ways: &["Sign in again", "reauthenticate", "claude auth login"],
        said: None,
        menus: &[],
        footer: &[],
        status: None,
    },
    Tool {
        program: "agy",
        need: Need { tool: "Antigravity", cmd: "agy login", or: None, menu: false },
        // `agy login --status`: "exit 0 if signed in, 1 otherwise" (its --help).
        marks: &["Error:", "error:", "✗", "⚠"],
        starts: &[
            "not signed in; run",
            "not signed in (",
            "stored CLI credentials are expired or revoked",
            "authentication expired; please sign in again",
        ],
        ways: &["sign in", "agy login"],
        said: None,
        // A first start (2026-12-17): "Welcome to the Antigravity CLI. You are currently not signed in."
        menus: &[
            "Welcome back! You are currently not signed in",
            "Welcome to the Antigravity CLI. You are currently not signed in",
            "You are currently not signed in",
        ],
        footer: &[],
        status: Some(&["login", "--status"]),
    },
    Tool {
        program: "dsh-tui",
        // It signs in inside only (`/login`), with no command of its own outside.
        need: Need { tool: "dsh-tui", cmd: "dsh-tui，在里面输入 /login", or: None, menu: false },
        // 0.3.0-rc.3 without a key (2026-12-18): "Turn failed: MISSING_CREDENTIAL: llm-deepseek: no API key for provider
        // route … export DEEPSEEK_API_KEY …". The ACCOUNT_* and INVALID_CREDENTIAL codes are its source's, not seen.
        // A first start without one: its "Connect a model" / 「连接模型」 page.
        marks: &["Turn failed: "],
        starts: &["MISSING_CREDENTIAL", "ACCOUNT_SIGN_IN_REQUIRED", "ACCOUNT_TOKEN_INVALID", "INVALID_CREDENTIAL"],
        ways: &["DEEPSEEK_API_KEY", "/login", "sign in", "credential"],
        said: None,
        menus: &["Connect a model", "连接模型"],
        footer: &[],
        status: None,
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
    let (code, fix) = (what_code(n), how_code(n));
    Why::coded(code, json!({"tool": n.tool}), format!("Host 用的 {} {}", n.tool, what(n))).fixed(&fix.code, fix.args, how(n))
}

/// The code of `Host 用的 {tool} ` and [`what`].
fn what_code(n: Need) -> &'static str {
    if n.menu {
        "comp_login_page"
    } else {
        "comp_login_again"
    }
}

/// [`how`]'s code. A tool signed in inside only names its command after its program (`dsh-tui，在里面输入 /login`).
fn how_code(n: Need) -> Coded {
    match n.or {
        _ if n.menu => Coded::new("comp_fix_login_page", json!({})),
        Some(or) => Coded::new("comp_fix_login_run_or", json!({"cmd": n.cmd, "or": or})),
        None => match n.cmd.split_once(INSIDE) {
            Some((prog, cmd)) => Coded::new("comp_fix_login_inside", json!({"prog": prog, "cmd": cmd})),
            None => Coded::new("comp_fix_login_run", json!({"cmd": n.cmd})),
        },
    }
}

/// What the command of a tool signed in inside only says between its program and what to type there.
const INSIDE: &str = "，在里面输入 ";

/// [`ask_text`]'s code and its args (`device` when there is one); the app fills in `why` and `how` from the
/// notice's `text_why_codes` / `text_fix_codes` ([`why`]'s codes).
pub fn ask_code(device: &str) -> Coded {
    match device {
        "" => Coded::new("notice_relogin", json!({})),
        d => Coded::new("notice_relogin_on", json!({"device": d})),
    }
}

/// What the user is told, once: on the phone, of the device `device` (empty: none known).
pub fn ask_text(device: &str, n: Need) -> String {
    let (tool, what, how) = (n.tool, what(n), how(n));
    match device {
        "" => format!("Host 用的 {tool} {what}，Host 自己登录不了。在 Host 所在的电脑上{how}。"),
        d => format!("{d} 上的 Host 用的 {tool} {what}，Host 自己登录不了。在{d} 上{how}。"),
    }
}

fn what(n: Need) -> &'static str {
    if n.menu {
        "停在登录页面"
    } else {
        "要重新登录"
    }
}

/// What to do, in words. At its sign-in page only there will do: another terminal's sign-in leaves the page as it is.
fn how(n: Need) -> String {
    match n.or {
        _ if n.menu => "到 Host 的终端里登录".into(),
        Some(or) => format!("运行 {}，或者在 Host 的终端里输入 {or}", n.cmd),
        None => format!("运行 {}", n.cmd),
    }
}

/// The tool's own read-only command that says whether it is signed in (after the program): none for a tool without one.
pub fn status_args(program: &str) -> Option<&'static [&'static str]> {
    let program = prog_name(program);
    TOOLS.iter().find(|t| t.program.eq_ignore_ascii_case(&program))?.status
}

/// Where `program` is: as given when it names a path; else the first of `path`'s directories, then those AI tools
/// are put in by their installers (the service may have a shorter PATH than the user's terminal), that has it.
pub fn find_program(program: &str, path: Option<&std::ffi::OsStr>, home: &std::path::Path) -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(program);
    if p.components().count() > 1 {
        return p.is_file().then(|| p.to_path_buf());
    }
    let more = [home.join(".local/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    let dirs: Vec<std::path::PathBuf> = path.map(|p| std::env::split_paths(p).collect()).unwrap_or_default();
    dirs.into_iter().chain(more).map(|d| d.join(program)).find(|f| f.is_file())
}

/// How many rows after its first an error may run on into.
const WRAPS: usize = 3;

/// What `program` (the first word of the Host's start command) wants, from the screen `text` (rows split by `\n`), among
/// the last `ROWS` rows that are not empty, the tool not having answered since: a row of its sign-in page (`menu`); a
/// row that begins with the tool's mark and its words (the rows it wraps into read with it) and names the way to sign
/// in; a row under the input box that says so.
pub fn need(program: &str, text: &str) -> Option<Need> {
    let program = prog_name(program);
    let tool = TOOLS.iter().find(|t| t.program.eq_ignore_ascii_case(&program))?;
    let rows: Vec<&str> = text.split('\n').map(str::trim).filter(|r| !r.is_empty()).collect();
    let marked = |r: &str| tool.marks.iter().any(|m| r.starts_with(m)) || tool.said.is_some_and(|s| r.starts_with(s));
    let from = rows.len().saturating_sub(ROWS);
    let answered = |i: usize| tool.said.is_some_and(|s| rows[i + 1..].iter().any(|r| r.starts_with(s)));
    let way = |error: &str| tool.ways.iter().any(|w| error.contains(&squeeze(w)));
    let menu = (from..rows.len()).any(|i| !answered(i) && tool.menus.iter().any(|m| squeeze(rows[i]).starts_with(&squeeze(m))));
    if menu {
        return Some(Need { menu: true, ..tool.need });
    }
    let error = (from..rows.len()).any(|i| {
        if answered(i) {
            return false;
        }
        let Some(rest) = tool.marks.iter().find_map(|m| rows[i].strip_prefix(m)) else { return false };
        // The rows it wraps into: up to the next that begins one of the tool's own.
        let more = rows[i + 1..].iter().take(WRAPS).take_while(|r| !marked(r));
        let error = squeeze(&std::iter::once(rest).chain(more.copied()).collect::<String>());
        tool.starts.iter().any(|w| error.starts_with(&squeeze(w))) && way(&error)
    });
    // Under the input box: the rows after the rule that follows its last prompt row (Claude Code's ❯).
    let under = rows.iter().rposition(|r| r.starts_with('❯')).and_then(|p| rows[p..].iter().position(|r| r.starts_with('─')).map(|q| p + q + 1));
    let footer = under.is_some_and(|u| {
        rows[u..].iter().map(|r| squeeze(r)).any(|r| tool.footer.iter().any(|f| r.contains(&squeeze(f))) && way(&r))
    });
    (error || footer).then_some(tool.need)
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
        assert!(!n.menu);

        let agy = need("agy", "Error: stored CLI credentials are expired or revoked; run `agy` to sign in again").unwrap();
        assert_eq!((agy.tool, agy.cmd, agy.menu), ("Antigravity", "agy login", false));
        assert_eq!(need("agy", "Error: not signed in; run 'agy login' to sign in"), Some(agy));
        assert_eq!(need("agy", "✗ authentication expired; please sign in again"), Some(agy));

        let oc = need("opencode", "Error: Sign in again to keep using your ChatGPT plan.").unwrap();
        assert_eq!((oc.tool, oc.cmd), ("OpenCode", "opencode auth login"));
        assert_eq!(need("opencode", "Error: Your session has expired. Please reauthenticate."), Some(oc));
    }

    /// Started without a sign-in, as seen on 2026-12-11 in a home of its own: Claude Code 2.1.345 waits at an empty box
    /// with the hint under it; Codex 0.172.0 at its sign-in page.
    #[test]
    fn a_tool_started_without_a_sign_in_is_read() {
        let rule = "─".repeat(60);
        let claude = [
            " ▐▛███▜▌   Claude Code v2.1.345",
            "▝▜█████▛▘  Opus 5.5 · API Usage Billing",
            &rule,
            "❯ ",
            &rule,
            "  ⏵⏵ auto mode on                                   Not logged in · run /login",
            "  ◐ medium · /effort",
        ]
        .join("\n");
        let n = need("claude", &claude).unwrap();
        assert_eq!((n.tool, n.menu), ("Claude Code", false));
        // The same words typed into the box are not under it.
        let typed = [&rule, "❯ Not logged in · run /login", &rule, "  ⏵⏵ auto mode on"].join("\n");
        assert_eq!(need("claude", &typed), None);

        let codex = [
            "  Welcome to Codex, OpenAI's command-line coding agent",
            "  Choose how you want to use Codex.",
            "> 1. Sign in with ChatGPT",
            "     Usage included with Plus, Pro, Business, and Enterprise plans",
            "  2. Sign in with Device Code",
            "     Sign in from another device with a one-time code",
            "  3. Sign in another way",
            "     Use an API key or another provider",
            "  Press enter to continue",
        ]
        .join("\n");
        let n = need("codex", &codex).unwrap();
        assert_eq!((n.tool, n.menu), ("Codex", true));
        let n = need("claude", "Select login method:\n\n ❯ 1. Claude account with subscription\n   2. Anthropic Console account").unwrap();
        assert!(n.menu);
        let n = need("agy", "Welcome back! You are currently not signed in.").unwrap();
        assert!(n.menu);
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

    /// agy's first start without a sign-in, as seen on 2026-12-17 in a home of its own.
    #[test]
    fn agys_first_sign_in_page_is_read() {
        let page = " Welcome to the Antigravity CLI. You are currently not signed in.\n\n ⣷ Signing in...\n\n Select login method:\n > 1. Continue with Google\n   2. Use enterprise SSO\n\n ↑/↓ Navigate · enter Select";
        assert!(need("agy", page).is_some_and(|n| n.menu));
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
        // Codex, OpenCode, agy quoting a 小弟's error (what `rapp term read` printed, or their own words): no mark.
        let quote = "  Your access token could not be refreshed. Please log out and sign in again.";
        assert_eq!(need("codex", quote), None);
        assert_eq!(need("codex", &format!("• 小弟 build 要重新登录：\n{quote}")), None);
        // Its own error, with its answer under it: older than what it said since.
        assert_eq!(need("codex", "■ unexpected status 401 Unauthorized: Missing bearer or basic authentication\n• 小弟的报错，已告诉东家"), None);
        assert_eq!(need("codex", "  Sign in with ChatGPT to use Codex\n• 这是小弟的首屏"), None);
        assert_eq!(need("opencode", "  Sign in again to keep using your ChatGPT plan."), None);
        // The bar beside each of its blocks, its own answer too.
        assert_eq!(need("opencode", "┃ Sign in again to keep using your ChatGPT plan, 小弟说的。"), None);
        assert_eq!(need("opencode", "I will ask the owner to sign in again."), None);
        assert_eq!(need("agy", "  stored CLI credentials are expired or revoked; run `agy` to sign in again"), None);
        assert_eq!(need("agy", "小弟说 not signed in; run 'agy login' to sign in"), None);
        // The mark and the words, but no way to sign in.
        assert_eq!(need("agy", "Error: not signed in (enterprise)"), None);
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
        let m = need("codex", "Choose how you want to use Codex.").unwrap();
        assert_eq!(why(m), Why::with_fix("Host 用的 Codex 停在登录页面", "到 Host 的终端里登录"));
        assert_eq!(ask_text("书房 Mac", m), "书房 Mac 上的 Host 用的 Codex 停在登录页面，Host 自己登录不了。在书房 Mac 上到 Host 的终端里登录。");
    }

    /// The words of the status come with codes (i18n spec §2.3); the tool and its command are what is filled in.
    #[test]
    fn the_status_words_have_codes() {
        let codes = |w: &Why| (Coded::list(&w.say_codes), Coded::list(&w.fix_codes));
        let n = need("claude", "  ⎿  Not logged in · Please run /login").unwrap();
        assert_eq!(
            codes(&why(n)),
            (
                json!([{"code": "comp_login_again", "args": {"tool": "Claude Code"}}]),
                json!([{"code": "comp_fix_login_run_or", "args": {"cmd": "claude auth login", "or": "/login"}}])
            )
        );
        let m = need("codex", "Choose how you want to use Codex.").unwrap();
        assert_eq!(codes(&why(m)), (json!([{"code": "comp_login_page", "args": {"tool": "Codex"}}]), json!([{"code": "comp_fix_login_page", "args": {}}])));
        let c = need("codex", "■ Your access token could not be refreshed. Please sign in again.").unwrap();
        assert_eq!(codes(&why(c)).1, json!([{"code": "comp_fix_login_run", "args": {"cmd": "codex login"}}]));
        let d = TOOLS[4].need;
        assert_eq!(d.tool, "dsh-tui");
        assert_eq!(why(d).fix.as_deref(), Some("运行 dsh-tui，在里面输入 /login"));
        assert_eq!(codes(&why(d)).1, json!([{"code": "comp_fix_login_inside", "args": {"prog": "dsh-tui", "cmd": "/login"}}]));
        assert_eq!(ask_code("").json(), json!({"code": "notice_relogin", "args": {}}));
        assert_eq!(ask_code("书房 Mac").json(), json!({"code": "notice_relogin_on", "args": {"device": "书房 Mac"}}));
    }

    #[test]
    fn dsh_tui_without_a_key() {
        // A turn without a key (0.3.0-rc.3, 2026-12-18), under its input box as it was.
        let turn = "› hello\nTurn failed: MISSING_CREDENTIAL: llm-deepseek: no API key for provider route \"deepseek-official\"; store DEEPSEEK_API_KEY\nthrough the credentials service (the web Models page writes it), or export DEEPSEEK_API_KEY in the launching environment\ndsh> Type a message. Enter sends; Ctrl+C cancels or exits.\n────────\nsession hello · /w\n deepseek-flash · reasoning standard · idle";
        let n = need("dsh-tui", turn).unwrap();
        assert_eq!((n.tool, n.menu), ("dsh-tui", false));
        // Its first start: the page to connect a model.
        let page = "  Connect a model\n  The terminal needs a model route before it can answer. Nothing is sent until you choose one.\n  ❯ Sign in with DeepSeek\n    Skip for now\n  ↑/↓ move · Enter select · Esc skip";
        assert!(need("dsh-tui", page).is_some());
        assert!(need("dsh-tui", &page.replace("Connect a model", "连接模型")).is_some());
        // Another failure is not a sign-in.
        assert_eq!(need("dsh-tui", "Turn failed: RATE_LIMITED: slow down\ndsh> x"), None);
        assert!(watched("/opt/homebrew/bin/dsh-tui"));
    }

    #[test]
    fn the_tools_own_status_command_is_found() {
        assert_eq!(status_args("claude"), Some(&["auth", "status"][..]));
        assert_eq!(status_args("/x/codex"), Some(&["login", "status"][..]));
        assert_eq!(status_args("agy"), Some(&["login", "--status"][..]));
        assert_eq!(status_args("opencode"), None, "no command of its own");
        assert_eq!(status_args("gemini"), None);
        let t = tempfile::tempdir().unwrap();
        let (a, home) = (t.path().join("a"), t.path().join("home"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(home.join(".local/bin")).unwrap();
        std::fs::write(home.join(".local/bin/claude"), "").unwrap();
        std::fs::write(a.join("codex"), "").unwrap();
        let path = std::ffi::OsString::from(a.as_os_str());
        assert_eq!(find_program("codex", Some(&path), &home), Some(a.join("codex")));
        assert_eq!(find_program("claude", Some(&path), &home), Some(home.join(".local/bin/claude")), "where installers put it");
        assert_eq!(find_program("agy-zq", Some(&path), &home), None);
        let full = a.join("codex");
        assert_eq!(find_program(full.to_str().unwrap(), None, &home), Some(full));
    }
}
