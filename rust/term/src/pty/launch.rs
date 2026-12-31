//! Platform terminal launchers. Linux windows run in their own transient user service,
//! so stopping rapp-service does not kill the terminal or its pty holder.

#[cfg(unix)]
use crate::by::{self, By};
use anyhow::{bail, Context};
#[cfg(unix)]
use std::collections::BTreeMap;
#[cfg(unix)]
use std::ffi::OsString;
#[cfg(unix)]
use std::io::{ErrorKind, Read};
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const START_TIMEOUT: &str = "terminal launcher did not respond within 5 s";
/// The Terminal tab script was cut off and no window came: macOS is most likely still asking, on that Mac,
/// whether rApp may control Terminal or System Events.
pub const NO_ANSWER: &str = "Terminal did not answer: on that Mac, allow rApp to control Terminal and System Events";
/// macOS would stop the Terminal tab script to ask whether rApp may control Terminal or System Events: the prompt
/// is up on that Mac, and the terminal was not opened.
pub const ASKING: &str = "macOS is asking on that Mac whether rApp may control Terminal: answer it there, then open again";
/// [`ASKING`] for Ghostty: the prompt about controlling Ghostty is up on that Mac, and the terminal was not opened.
pub const GHOSTTY_ASKING: &str =
    "macOS is asking on that Mac whether rApp may control Ghostty: answer it there, then open again";
/// [`NO_ANSWER`] for Ghostty: its script was cut off and no window came.
pub const GHOSTTY_NO_ANSWER: &str = "Ghostty did not answer: on that Mac, allow rApp to control Ghostty";
/// rApp may not control Ghostty, and Terminal could not be used instead ([`open`]): nothing opened.
pub const GHOSTTY_DENIED: &str =
    "rApp may not control Ghostty on that Mac: allow it in System Settings › Privacy & Security › Automation";

/// The user refused rApp control of Terminal: a background open (which only has `do script`) fails until it is allowed.
pub const TERMINAL_DENIED: &str =
    "rApp may not control Terminal on that Mac: allow it in System Settings › Privacy & Security › Automation";

/// The Terminal script was cut off though rApp may control all it talks to: no permission is missing, the Mac is slow.
pub const TERMINAL_SLOW: &str = "Terminal did not answer in time: that Mac is busy, try again";
/// [`TERMINAL_SLOW`] for Ghostty.
pub const GHOSTTY_SLOW: &str = "Ghostty did not answer in time: that Mac is busy, try again";
/// [`GHOSTTY_ASKING`] for iTerm.
pub const ITERM_ASKING: &str =
    "macOS is asking on that Mac whether rApp may control iTerm: answer it there, then open again";
/// macOS would ask whether rApp may control the terminal app, but this account is not on the screen of that Mac (the
/// login window or another account is): the prompt cannot be seen there, and the terminal was not opened.
pub const OFFSCREEN: &str =
    "this account is not on the screen of that Mac, so macOS cannot ask for permission: log in to it there, then open again";

/// What an open refused because macOS would ask says: `asking` (that app's) when this account is `on_screen`, else
/// [`OFFSCREEN`], since the prompt is then nowhere to be seen.
pub fn asking_here(asking: &'static str, on_screen: bool) -> &'static str {
    if on_screen { asking } else { OFFSCREEN }
}

/// macOS would ask whether rApp may control Terminal, but no prompt came up on the screen (SF-261213-33): there is
/// nothing to answer, so the person is sent to System Settings instead.
pub const NOT_ASKED: &str =
    "Terminal needs permission on that Mac, but no prompt is on the screen: allow rApp in System Settings › Privacy & Security › Automation";
/// [`NOT_ASKED`] for Ghostty.
pub const GHOSTTY_NOT_ASKED: &str =
    "Ghostty needs permission on that Mac, but no prompt is on the screen: allow rApp in System Settings › Privacy & Security › Automation";
/// [`NOT_ASKED`] for iTerm.
pub const ITERM_NOT_ASKED: &str =
    "iTerm needs permission on that Mac, but no prompt is on the screen: allow rApp in System Settings › Privacy & Security › Automation";

/// The [`NOT_ASKED`] of an app's asking error (`ASKING`, `GHOSTTY_ASKING`, `ITERM_ASKING`); None for any other error.
pub fn not_asked(e: &str) -> Option<&'static str> {
    match e {
        ASKING => Some(NOT_ASKED),
        GHOSTTY_ASKING => Some(GHOSTTY_NOT_ASKED),
        ITERM_ASKING => Some(ITERM_NOT_ASKED),
        _ => None,
    }
}

/// What an open refused as macOS would ask says: that it asks only when its prompt was `seen` on the screen, else
/// [`not_asked`]. Any other error as it is.
pub fn asked_words(e: &str, seen: bool) -> &str {
    match not_asked(e) {
        Some(n) if !seen => n,
        _ => e,
    }
}

/// [`GHOSTTY_NO_ANSWER`] for iTerm.
pub const ITERM_NO_ANSWER: &str = "iTerm did not answer: on that Mac, allow rApp to control iTerm";
/// [`GHOSTTY_DENIED`] for iTerm.
pub const ITERM_DENIED: &str =
    "rApp may not control iTerm on that Mac: allow it in System Settings › Privacy & Security › Automation";
/// [`TERMINAL_SLOW`] for iTerm.
pub const ITERM_SLOW: &str = "iTerm did not answer in time: that Mac is busy, try again";

/// What a cut-off open of `app` says: which app did not answer, and whether a permission may be why (`allowed`: rApp
/// has them all, so it is not).
pub fn no_answer(app: &str, allowed: bool) -> &'static str {
    match (app, allowed) {
        (GHOSTTY, false) => GHOSTTY_NO_ANSWER,
        (GHOSTTY, true) => GHOSTTY_SLOW,
        (ITERM, false) => ITERM_NO_ANSWER,
        (ITERM, true) => ITERM_SLOW,
        (_, false) => NO_ANSWER,
        (_, true) => TERMINAL_SLOW,
    }
}

/// Whether the error `e` is a cut-off open's ([`no_answer`]): its window may still come.
pub fn is_no_answer(e: &str) -> bool {
    [NO_ANSWER, GHOSTTY_NO_ANSWER, ITERM_NO_ANSWER, TERMINAL_SLOW, GHOSTTY_SLOW, ITERM_SLOW].contains(&e)
}

/// Whether a terminal asked for in `app` came up in Terminal instead ([`open`] does that when macOS refuses rApp control
/// of Ghostty or iTerm), by the `TERM_PROGRAM` its window has.
pub fn in_terminal_instead(app: &str, term_program: Option<&str>) -> bool {
    (app == GHOSTTY || app == ITERM) && term_program == Some("Apple_Terminal")
}

/// Whether a new window may bring its app to the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum How {
    /// The app comes to the front, as for a person who asked for a terminal.
    #[default]
    Front,
    /// Whatever is in front stays there.
    Background,
}

/// How [`open`] went when it did not fail.
#[derive(Debug, PartialEq)]
pub enum Launched {
    /// The launcher answered.
    Yes,
    /// The Terminal tab script was cut off: `file` may or may not run.
    CutOff,
}
pub const NO_DESKTOP: &str = "no graphical desktop session is available";
#[cfg(unix)]
const LINUX_APPS: &[&str] = &["ghostty", "kitty", "alacritty", "foot", "wezterm", "gnome-terminal", "konsole", "xterm"];
/// The terminal "window" of a Linux machine with no desktop (headless design §3): a detached tmux session. Offered only
/// when there is no desktop, so a desktop (Omarchy) lists exactly what it did before.
pub const TMUX: &str = "tmux";
/// The size a new tmux window starts at; the asker's size follows through `tmux resize-window`.
#[cfg(unix)]
const TMUX_SIZE: (&str, &str) = ("120", "40");
#[cfg(unix)]
const DESKTOP_ENV: &[&str] = &[
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "HYPRLAND_INSTANCE_SIGNATURE",
    // The desktop's own terminal (linux-parity #9, desktop_terminal).
    "TERMINAL",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_ID",
    "XDG_SESSION_TYPE",
    "DBUS_SESSION_BUS_ADDRESS",
    "XAUTHORITY",
    "PATH",
];

/// `s` in single quotes for `sh`.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// What a restored terminal does with the command it would pre-type.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Prefill {
    /// Types it and leaves it for the user to run.
    #[default]
    Wait,
    /// Types it and runs it (`--enter`).
    Run,
    /// Types nothing (`--bare`): `serve` types what is to run, through the gates.
    Bare,
}

/// The content of a `.command` file that runs `bin run` in `dir` for `ticket`, with `shell` as a login shell.
/// With `cwd`, the shell starts in that directory; with `restore`, `run` restores the saved terminal of that key;
/// with `name`, the terminal is called that; with `by`, it remembers who opened it; `prefill` is what a restored terminal does with
/// the command it would pre-type (only with `restore`: `run` takes `--enter` and `--bare` with nothing else).
#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
pub fn command_file(
    bin: &Path,
    dir: &Path,
    ticket: &str,
    shell: &str,
    cwd: Option<&Path>,
    restore: Option<&str>,
    name: Option<&str>,
    by: Option<&By>,
    prefill: Prefill,
) -> String {
    let restore = restore.map(|k| format!(" --restore {}", quote(k))).unwrap_or_default();
    let restore = match prefill {
        _ if restore.is_empty() => restore,
        Prefill::Wait => restore,
        Prefill::Run => format!("{restore} --enter"),
        Prefill::Bare => format!("{restore} --bare"),
    };
    let name = name.map(|n| format!(" --name {}", quote(n))).unwrap_or_default();
    let by = by.map(|b| serde_json::to_string(b).expect("always serializes"));
    let by = by.map(|b| format!("export {}={}\n", by::ENV, quote(&b))).unwrap_or_default();
    let cwd = cwd.map(|c| format!(" --cwd {}", quote(&c.to_string_lossy()))).unwrap_or_default();
    format!(
        "#!/bin/sh\n{by}exec {} run --dir {} --ticket {}{restore}{name}{cwd} -- {} -l\n",
        quote(&bin.to_string_lossy()), quote(&dir.to_string_lossy()), quote(ticket), quote(shell)
    )
}

#[cfg(unix)]
fn executable(name: &str) -> Option<PathBuf> {
    executable_in(name, &std::env::var_os("PATH").unwrap_or_default())
}

#[cfg(unix)]
fn executable_in(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|p| p.join(name))
        .find(|p| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            { p.is_file() }
        })
        .and_then(|p| p.canonicalize().ok())
}

/// A long-running service may have started before the desktop. Prefer the user
/// manager's current session environment, without importing arbitrary variables.
/// Also used when the service opens its connection manager after a later login.
/// This can wait for the user manager; call it off the async I/O runtime.
#[cfg(unix)]
pub fn desktop_env() -> BTreeMap<String, String> {
    let mut env: BTreeMap<_, _> = DESKTOP_ENV.iter()
        .filter_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()).map(|v| ((*k).to_string(), v)))
        .collect();
    let mut cmd = Command::new("systemctl");
    cmd.args(["--user", "show-environment", "--output=json"]);
    if let Some(out) = bounded_output(&mut cmd, Duration::from_secs(2)) {
        if let Ok(values) = serde_json::from_slice::<BTreeMap<String, String>>(&out) {
            for (k, v) in values {
                if DESKTOP_ENV.contains(&k.as_str()) && !v.is_empty() {
                    // Include newly installed desktop tools, retaining explicit
                    // service PATH overrides ahead of the manager's directories.
                    let v = if k == "PATH" {
                        env.get(&k).map_or(v.clone(), |old| format!("{old}:{v}"))
                    } else { v };
                    env.insert(k, v);
                }
            }
        }
    }
    env
}

/// An unavailable user bus must not hang terminal lists or watches. Read stdout
/// without blocking so descendants holding stdout open cannot outlive the deadline.
#[cfg(unix)]
#[derive(Debug, PartialEq)]
pub(crate) enum CommandFailure { Failed, TimedOut }

#[cfg(unix)]
fn bounded_output(cmd: &mut Command, limit: Duration) -> Option<Vec<u8>> {
    bounded_command(cmd, limit).ok()
}

#[cfg(unix)]
pub(crate) fn bounded_command(cmd: &mut Command, limit: Duration) -> Result<Vec<u8>, CommandFailure> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        .map_err(|_| CommandFailure::Failed)?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let end = Instant::now() + limit;
    let result = (|| {
        // SAFETY: stdout owns this live pipe fd; no other code uses or changes it.
        let fd = stdout.as_raw_fd();
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            return Err(CommandFailure::Failed);
        }
        let mut out = Vec::new();
        let mut eof = false;
        let mut buf = [0; 8192];
        loop {
            if Instant::now() >= end { return Err(CommandFailure::TimedOut); }
            match stdout.read(&mut buf) {
                Ok(0) => eof = true,
                Ok(n) => {
                    if out.len() + n > 1024 * 1024 { return Err(CommandFailure::Failed); }
                    out.extend_from_slice(&buf[..n]);
                    continue;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {},
                Err(_) => return Err(CommandFailure::Failed),
            }
            if let Some(status) = child.try_wait().map_err(|_| CommandFailure::Failed)? {
                if !status.success() { return Err(CommandFailure::Failed); }
                if eof { return Ok(out); }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(unix)]
fn has_desktop(env: &BTreeMap<String, String>) -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|k| env.get(*k).is_some_and(|v| !v.is_empty()))
}

/// The macOS id of Ghostty (Linux uses the lowercase executable name in `LINUX_APPS`).
pub const GHOSTTY: &str = "Ghostty";
/// Ghostty's bundle identifier.
pub const GHOSTTY_BUNDLE: &str = "com.mitchellh.ghostty";
/// iTerm's name in the launcher list, and its bundle id.
pub const ITERM: &str = "iTerm";
pub const ITERM_BUNDLE: &str = "com.googlecode.iterm2";

/// The bundle id rApp asks macOS about to control `app` alone; None for Terminal (it also needs System Events).
pub fn bundle_of(app: &str) -> Option<&'static str> {
    match app {
        GHOSTTY => Some(GHOSTTY_BUNDLE),
        ITERM => Some(ITERM_BUNDLE),
        _ => None,
    }
}

/// Ghostty 1.4 is the first with AppleScript support.
#[cfg(unix)]
fn ghostty_new_enough(version: &str) -> bool {
    fn num(s: &str) -> Option<u32> {
        let d: String = s.chars().take_while(char::is_ascii_digit).collect();
        d.parse().ok()
    }
    let mut parts = version.trim().split('.');
    match (parts.next().and_then(num), parts.next().and_then(num)) {
        (Some(major), Some(minor)) => (major, minor) >= (1, 4),
        _ => false,
    }
}

/// What a probe found out: its output, `Some(None)` for a plain no, None when it was cut off and says nothing.
#[cfg(unix)]
fn answer_of(r: Result<Vec<u8>, CommandFailure>) -> Option<Option<Vec<u8>>> {
    match r {
        Ok(out) => Some(Some(out)),
        Err(CommandFailure::Failed) => Some(None),
        Err(CommandFailure::TimedOut) => None,
    }
}

/// Whether `app` is here: as its probe says, or, when that says nothing (a busy Mac), as in `last`.
#[cfg(unix)]
fn here(seen: Option<bool>, app: &str, last: &[String]) -> bool {
    seen.unwrap_or_else(|| last.iter().any(|l| l == app))
}

/// Whether iTerm is installed; None when that cannot be told now.
#[cfg(unix)]
fn iterm_here() -> Option<bool> {
    let mut c = Command::new("open");
    c.args(["-Ra", "iTerm"]);
    answer_of(bounded_command(&mut c, Duration::from_secs(2))).map(|o| o.is_some())
}

/// Whether a Ghostty.app new enough is installed; None when that cannot be told now.
#[cfg(unix)]
fn ghostty_here() -> Option<bool> {
    let mut dirs = vec![PathBuf::from("/Applications/Ghostty.app")];
    if let Some(home) = std::env::var_os("HOME") { dirs.push(Path::new(&home).join("Applications/Ghostty.app")); }
    let Some(app) = dirs.into_iter().find(|p| p.is_dir()) else { return Some(false) };
    let mut c = Command::new("plutil");
    c.args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"]).arg(app.join("Contents/Info.plist"));
    let out = answer_of(bounded_command(&mut c, Duration::from_secs(2)))?;
    Some(out.is_some_and(|o| ghostty_new_enough(&String::from_utf8_lossy(&o))))
}

/// Known IDs are a platform allowlist, never an executable supplied by a peer.
pub fn known(app: &str) -> bool {
    #[cfg(windows)]
    {
        ["Windows Terminal", "控制台窗口"].contains(&app)
    }
    #[cfg(unix)]
    if cfg!(target_os = "linux") { LINUX_APPS.contains(&app) || app == TMUX } else { ["Terminal", "iTerm", GHOSTTY].contains(&app) }
}

/// Linux's terminal programs: with a desktop, the window apps installed (none without `systemd-run`, as before);
/// with none, tmux alone when it is installed (`has` says whether a program is on the PATH).
#[cfg(unix)]
fn linux_launchers(desktop: bool, systemd_run: bool, preferred: Option<&str>, has: impl Fn(&str) -> bool) -> Vec<String> {
    if !desktop {
        return if has(TMUX) { vec![TMUX.into()] } else { Vec::new() };
    }
    if !systemd_run {
        return Vec::new();
    }
    let mut found: Vec<String> = LINUX_APPS.iter().filter(|a| has(a)).map(|a| (*a).into()).collect();
    // The desktop's own terminal first (linux-parity #9); the person's order, when there is one, still comes after.
    if let Some(i) = preferred.and_then(|p| found.iter().position(|f| f == p)) {
        let own = found.remove(i);
        found.insert(0, own);
    }
    found
}

/// The terminal the desktop itself opens, among [`LINUX_APPS`]: `$TERMINAL` (a name or a path), else the first entry
/// of xdg-terminal-exec's list (`xdg-terminals.list`, Omarchy's way: desktop ids like `Alacritty.desktop`). None when
/// neither names one rApp knows.
#[cfg(unix)]
fn desktop_terminal(terminal: Option<&str>, xdg_list: Option<&str>) -> Option<&'static str> {
    let named = |s: &str| LINUX_APPS.iter().copied().find(|a| *a == s);
    if let Some(t) = terminal.map(str::trim).filter(|t| !t.is_empty()) {
        if let Some(a) = named(t.rsplit('/').next().unwrap_or(t)) {
            return Some(a);
        }
    }
    let first = xdg_list?.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))?;
    let id = first.trim_end_matches(".desktop").to_ascii_lowercase();
    if id.ends_with("gnome.terminal") {
        return Some("gnome-terminal");
    }
    LINUX_APPS.iter().copied().find(|a| id == *a || id.ends_with(&format!(".{a}")))
}

/// [`desktop_terminal`] of this desktop: `env`'s `TERMINAL`, and the person's `xdg-terminals.list` (else the system's).
#[cfg(unix)]
fn this_desktop_terminal(env: &BTreeMap<String, String>) -> Option<&'static str> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    let list = config
        .and_then(|c| std::fs::read_to_string(c.join("xdg-terminals.list")).ok())
        .or_else(|| std::fs::read_to_string("/etc/xdg/xdg-terminals.list").ok());
    desktop_terminal(env.get("TERMINAL").map(String::as_str), list.as_deref())
}

/// The tmux session a terminal opened from `file` lives in: `rapp-<file name>`, with only characters tmux keeps in a
/// session name. The launch file is new for every open, so two never share a name.
#[cfg(unix)]
pub fn tmux_session(file: &Path) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let clean: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    format!("rapp-{clean}")
}

/// A launch file of [`command_file`] as tmux runs it (Linux alignment check #12): tmux gives its own `TERM` (`screen` on
/// an older one) and no `COLORTERM`, so the terminal says what a terminal app says; a machine whose language is not
/// UTF-8 (`C`, `POSIX`, none) gets `C.UTF-8`, so Chinese is typed and shown right. The shell's own start files come
/// after it and may set their own.
pub fn tmux_env(file: &str) -> String {
    const ENV: &str = "export TERM=xterm-256color COLORTERM=truecolor\n\
        case \"${LANG:-}\" in *[Uu][Tt][Ff]-8 | *[Uu][Tt][Ff]8 | *[Uu][Tt][Ff]-8@* | *[Uu][Tt][Ff]8@*) ;; *) export LANG=C.UTF-8 ;; esac\n";
    match file.strip_prefix("#!/bin/sh\n") {
        Some(rest) => format!("#!/bin/sh\n{ENV}{rest}"),
        None => format!("{ENV}{file}"),
    }
}

/// The tmux server rApp's terminals live in (Linux alignment check #4): a socket of its own, `tmux -L rapp`, so the
/// owner's own tmux, and its `kill-server`, is another one. A pane's own `tmux` commands find it through `$TMUX`.
pub const TMUX_SOCKET: &str = "rapp";

/// The tmux session of the terminal called `name` that was opened with `ticket` (Linux alignment check #4):
/// `rapp-<name>-<ticket>`, the name as far as tmux keeps it (letters, digits and `_`; anything else one `-`; at most 32),
/// and the ticket that keeps two of one name apart. `tmux attach -t rapp-<name>` finds it by the start of its name.
#[cfg(unix)]
pub fn tmux_named(name: &str, ticket: &str) -> String {
    let mut clean = String::new();
    for c in name.chars() {
        let c = if c.is_alphanumeric() || c == '_' { c } else { '-' };
        if c == '-' && (clean.is_empty() || clean.ends_with('-')) {
            continue;
        }
        clean.push(c);
    }
    let clean: String = clean.chars().take(32).collect();
    let ticket: String = ticket.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    match clean.trim_end_matches('-') {
        "" => format!("rapp-{ticket}"),
        n => format!("rapp-{n}-{ticket}"),
    }
}

/// Names the tmux session of `pane` (this process's, [`super::fit::tmux_pane`]) after the terminal `name` opened with
/// `ticket`, in a thread of its own: nothing waits for it, and a tmux that cannot is left as it is.
#[cfg(unix)]
pub fn tmux_rename(pane: &str, name: &str, ticket: &str) {
    let (pane, session) = (pane.to_string(), tmux_named(name, ticket));
    std::thread::spawn(move || {
        let mut c = Command::new(TMUX);
        c.args(["rename-session", "-t", &pane, &session]);
        let _ = bounded_command(&mut c, Duration::from_secs(5));
    });
}

/// `tmux new-session -d`: started here, not through `systemd-run --user` (with nobody logged in there may be no user
/// manager). The tmux server is a process of its own, so stopping or upgrading the service leaves the terminal be.
#[cfg(unix)]
fn tmux_command(file: &Path) -> Command {
    let mut c = Command::new(TMUX);
    c.args(["-L", TMUX_SOCKET, "new-session", "-d", "-s", &tmux_session(file), "-x", TMUX_SIZE.0, "-y", TMUX_SIZE.1]);
    c.arg(format!("/bin/sh {}", quote(&file.display().to_string())));
    c
}

/// The terminal programs this machine can open a window with right now; `last` is what the last look found, for an
/// app that cannot be told now.
#[cfg_attr(windows, allow(unused_variables))]
pub fn launchers(last: &[String]) -> Vec<String> {
    #[cfg(windows)]
    {
        match super::launch_win::host_here() {
            super::launch_win::Host::WindowsTerminal(_) => {
                vec!["Windows Terminal".into(), "控制台窗口".into()]
            }
            super::launch_win::Host::Console => vec!["控制台窗口".into()],
        }
    }
    #[cfg(unix)]
    {
        if cfg!(target_os = "linux") {
            let env = desktop_env();
            let path = std::ffi::OsStr::new(env.get("PATH").map(String::as_str).unwrap_or(""));
            return linux_launchers(has_desktop(&env), executable("systemd-run").is_some(), this_desktop_terminal(&env), |a| {
                executable_in(a, path).is_some()
            });
        }
        if !cfg!(target_os = "macos") { return Vec::new(); }
        let mut v = vec!["Terminal".to_string()];
        if here(iterm_here(), "iTerm", last) { v.push("iTerm".into()); }
        if here(ghostty_here(), GHOSTTY, last) { v.push(GHOSTTY.into()); }
        v
    }
}

/// `found` as a person ordered it: those in `order` first, in its order, then the rest as found.
pub fn in_order(mut found: Vec<String>, order: &[String]) -> Vec<String> {
    found.sort_by_key(|f| order.iter().position(|o| o == f).unwrap_or(usize::MAX));
    found
}

/// Keep every path as a separate argument. The launcher never runs a peer's shell expression.
#[cfg(unix)]
fn terminal_args(app: &str, file: &Path) -> anyhow::Result<Vec<OsString>> {
    let prefix: &[&str] = match app {
        "ghostty" | "alacritty" | "xterm" => &["-e"],
        "kitty" | "foot" => &["--"],
        "wezterm" => &["start", "--always-new-process", "--"],
        "gnome-terminal" => &["--wait", "--"],
        "konsole" => &["--separate", "-e"],
        _ => bail!("unknown terminal app"),
    };
    let mut args: Vec<_> = prefix.iter().map(OsString::from).collect();
    // The private launch file need not be executable; /bin/sh reads it as data.
    args.extend([OsString::from("/bin/sh"), file.as_os_str().to_owned()]);
    Ok(args)
}

#[cfg(unix)]
fn linux_command(app: &str, file: &Path, env: &BTreeMap<String, String>) -> anyhow::Result<Command> {
    if !has_desktop(env) { bail!(NO_DESKTOP); }
    let args = terminal_args(app, file)?;
    let path = std::ffi::OsStr::new(env.get("PATH").map(String::as_str).unwrap_or(""));
    let terminal = executable_in(app, path).context("the terminal app is no longer installed")?;
    let mut c = Command::new("systemd-run");
    c.args(["--user", "--quiet", "--collect", "--no-ask-password", "--service-type=exec", "--expand-environment=no"]);
    for (key, value) in env { c.arg(format!("--setenv={key}={value}")); }
    c.arg("--").arg(terminal).args(args);
    Ok(c)
}

/// Hyprland: the exec rule a window opened in the background gets. Its own special workspace keeps it out of sight
/// and without the focus (`hyprctl dispatch togglespecialworkspace rapp` shows them), so whatever is in front stays
/// there and a tiled workspace is not split under the owner's hands.
#[cfg(unix)]
const HYPR_BACKGROUND_RULE: &str = "workspace special:rapp silent";

/// Hyprland, [`How::Background`]: `hyprctl dispatch exec "[rule] <terminal> -e /bin/sh <file>"`, every word quoted for
/// the `/bin/sh -c` Hyprland runs it with. The terminal gets Hyprland's own session environment and is Hyprland's
/// child, out of the service's cgroup like `systemd-run`'s. None without Hyprland, hyprctl or the terminal, or for a
/// path that is not UTF-8: the usual launch then.
#[cfg(unix)]
fn hypr_background(app: &str, file: &Path, env: &BTreeMap<String, String>) -> Option<Command> {
    if !env.contains_key("HYPRLAND_INSTANCE_SIGNATURE") {
        return None;
    }
    let path = std::ffi::OsStr::new(env.get("PATH").map(String::as_str).unwrap_or(""));
    let hyprctl = executable_in("hyprctl", path)?;
    let terminal = executable_in(app, path)?;
    let words: Option<Vec<String>> = std::iter::once(terminal.into_os_string())
        .chain(terminal_args(app, file).ok()?)
        .map(|w| w.into_string().ok().map(|w| format!("'{}'", w.replace('\'', r"'\''"))))
        .collect();
    let mut c = Command::new(hyprctl);
    c.args(["dispatch", "exec", &format!("[{HYPR_BACKGROUND_RULE}] {}", words?.join(" "))]).envs(env);
    Some(c)
}

/// Terminal's AppleScript has no new-tab command, and `open -a` always makes a new window. So: raise the frontmost
/// window that holds the tab on the source tty (item 3, when it is not empty) or else already holds a `marker`
/// process (a terminal rapp opened), press ⌘T there, and run `file` in the tab
/// that appears. Terminal reports each native tab as a window of its own, so the new tab is the window whose id was
/// not there before ⌘T. Answers `tab` once `file` runs; anything else means it did not run.
#[cfg(unix)]
const TERMINAL_TAB: &str = r#"on run argv
	set f to item 1 of argv
	set marker to item 2 of argv
	set srcTty to item 3 of argv
	if not (application "Terminal" is running) then return "none"
	tell application "Terminal"
		set target to missing value
		if srcTty is not "" then
			repeat with w in windows
				repeat with t in tabs of w
					try
						if (tty of t) is srcTty then
							set target to contents of w
							exit repeat
						end if
					end try
				end repeat
				if target is not missing value then exit repeat
			end repeat
		end if
		if target is missing value then
		repeat with w in windows
			repeat with t in tabs of w
				try
					if (processes of t) contains marker then
						set target to contents of w
						exit repeat
					end if
				end try
			end repeat
			if target is not missing value then exit repeat
		end repeat
		end if
		if target is missing value then return "none"
		set known to id of every window
		try
			set miniaturized of target to false
		end try
		set index of target to 1
		activate
	end tell
	set raised to false
	repeat 20 times
		delay 0.05
		tell application "System Events" to set raised to frontmost of process "Terminal"
		if raised then exit repeat
	end repeat
	if not raised then return "not-front"
	delay 0.1
	tell application "System Events" to keystroke "t" using command down
	repeat 30 times
		delay 0.1
		tell application "Terminal"
			repeat with w in windows
				if known does not contain (id of w) then
					do script (" exec /bin/sh " & quoted form of f) in selected tab of w
					return "tab"
				end if
			end repeat
		end tell
	end repeat
	return "no-tab"
end run
"#;

/// The background open of Terminal: `do script` in a new window, which leaves the front alone (the menu item for a
/// tab, and `open -g`, both bring Terminal forward by themselves, so a background terminal is a window, not a tab).
/// Item 1 is the file. Answers `window` once `file` runs.
#[cfg(unix)]
const TERMINAL_BACKGROUND: &str = r#"on run argv
	tell application "Terminal" to do script (" exec /bin/sh " & quoted form of (item 1 of argv))
	return "window"
end run
"#;

/// Bring the Terminal tab on the tty in item 1 to the front: its window un-minimized and first, the tab selected,
/// Terminal active. Answers `front` when it found the tab; anything else means there is no such tab.
#[cfg(unix)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const TERMINAL_FRONT: &str = r#"on run argv
	set wanted to item 1 of argv
	if not (application "Terminal" is running) then return "none"
	tell application "Terminal"
		repeat with w in windows
			repeat with t in tabs of w
				try
					if (tty of t) is wanted then
						try
							set miniaturized of w to false
						end try
						set selected of t to true
						set index of w to 1
						activate
						return "front"
					end if
				end try
			end repeat
		end repeat
	end tell
	return "none"
end run
"#;

/// Bring the Ghostty terminal on the tty in item 1 to the front: `focus` raises its window and selects its tab, then
/// Ghostty is made active. Answers `front` when it found the terminal; anything else means there is none.
#[cfg(unix)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const GHOSTTY_FRONT: &str = r#"on run argv
	set wanted to item 1 of argv
	if not (application "Ghostty" is running) then return "none"
	tell application "Ghostty"
		set found to every terminal whose tty is wanted
		if found is {} then return "none"
		focus (item 1 of found)
		activate
		return "front"
	end tell
end run
"#;

/// [`GHOSTTY_FRONT`] for iTerm: its session on the tty in item 1 is selected, with its tab and window.
#[cfg(unix)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const ITERM_FRONT: &str = r#"on run argv
	set wanted to item 1 of argv
	if not (application "iTerm" is running) then return "none"
	tell application "iTerm"
		repeat with w in windows
			repeat with tb in tabs of w
				repeat with s in sessions of tb
					try
						if (tty of s) is wanted then
							tell s to select
							tell tb to select
							tell w to select
							activate
							return "front"
						end if
					end try
				end repeat
			end repeat
		end repeat
	end tell
	return "none"
end run
"#;

/// Why [`front`] did not bring a tab forward.
#[derive(Debug, PartialEq)]
pub enum FrontRefused {
    /// No tab of the holder's app is on that tty (an app rapp cannot drive, or it is not running).
    NotFound,
    /// macOS is asking whether rApp may control the app (Terminal or Ghostty).
    Consent,
    /// The user refused rApp control of the app (系统设置 › 隐私与安全性 › 自动化 turns it back on).
    Denied,
    /// This platform cannot bring a window forward.
    Unsupported,
}

impl FrontRefused {
    pub fn as_str(&self) -> &'static str {
        match self {
            FrontRefused::NotFound => "not-found",
            FrontRefused::Consent => "consent",
            FrontRefused::Denied => "denied",
            FrontRefused::Unsupported => "unsupported",
        }
    }
}

/// Bring the tab on `tty` to the front, in Ghostty when `app` (the holder's `TERM_PROGRAM`) is `ghostty`, else in
/// Terminal. A test launcher is run as `<launch_with> --front <tty>`: it succeeding means found.
#[cfg(unix)]
pub fn front(tty: &str, app: Option<&str>, launch_with: Option<&Path>) -> Result<(), FrontRefused> {
    let limit = Duration::from_secs(10);
    if let Some(p) = launch_with {
        let mut c = Command::new(p);
        c.arg("--front").arg(tty);
        return bounded_command(&mut c, limit).map(|_| ()).map_err(|_| FrontRefused::NotFound);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        front_linux(tty, limit)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (tty, app);
        Err(FrontRefused::Unsupported)
    }
    #[cfg(target_os = "macos")]
    {
        let (bundle, script) = match app {
            Some("ghostty") => (GHOSTTY_BUNDLE, GHOSTTY_FRONT),
            Some("iTerm.app") => (ITERM_BUNDLE, ITERM_FRONT),
            _ => (super::consent::TERMINAL, TERMINAL_FRONT),
        };
        // Asked first, about that app alone (the script talks to nothing else): it would only hang on the prompt, and
        // when the user refused, fail as if there were no such tab.
        match super::consent::front_of(bundle) {
            super::consent::Front::Ask => return Err(FrontRefused::Consent),
            super::consent::Front::Denied => return Err(FrontRefused::Denied),
            super::consent::Front::Go => {}
        }
        let mut c = Command::new("osascript");
        c.arg("-e").arg(script).arg(tty);
        match bounded_command(&mut c, limit) {
            Ok(out) if String::from_utf8_lossy(&out).trim() == "front" => Ok(()),
            _ => Err(FrontRefused::NotFound),
        }
    }
}

/// Parses `(ppid, tty_nr)` from a Linux `/proc/<pid>/stat` line (handling spaces and `)` inside `comm`).
#[cfg(target_os = "linux")]
fn proc_ppid_and_tty(stat: &str) -> Option<(u32, i64)> {
    let tail = stat.rsplit_once(')')?.1;
    let mut fields = tail.split_whitespace();
    let _state = fields.next()?;
    let ppid = fields.next()?.parse::<u32>().ok()?;
    let _pgrp = fields.next()?;
    let _session = fields.next()?;
    let tty_nr = fields.next()?.parse::<i64>().ok()?;
    Some((ppid, tty_nr))
}

/// Collects ancestor PIDs (closest first) of all current-user processes attached to `tty`.
#[cfg(target_os = "linux")]
fn linux_tty_ancestors(tty: &str) -> Vec<u32> {
    use std::os::unix::fs::MetadataExt;
    let Ok(meta) = std::fs::metadata(tty) else { return Vec::new() };
    let target_rdev = meta.rdev() as i64;
    let tty_path = Path::new(tty);
    // SAFETY: libc::getuid is always safe to call.
    let my_uid = unsafe { libc::getuid() };
    let mut seeds = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else { return Vec::new() };
    for ent in rd.flatten() {
        let Some(pid) = ent.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let p = ent.path();
        if !std::fs::metadata(&p).is_ok_and(|m| m.uid() == my_uid) {
            continue;
        }
        let fd0_match = std::fs::read_link(p.join("fd/0")).is_ok_and(|l| l == tty_path);
        let stat_match = !fd0_match
            && target_rdev != 0
            && std::fs::read_to_string(p.join("stat"))
                .ok()
                .and_then(|s| proc_ppid_and_tty(&s))
                .is_some_and(|(_, nr)| nr == target_rdev);
        if fd0_match || stat_match {
            seeds.push(pid);
        }
    }
    let mut ancestors = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for seed in seeds {
        let mut cur = seed;
        for _ in 0..32 {
            if cur <= 1 || !seen.insert(cur) {
                break;
            }
            ancestors.push(cur);
            let Some((ppid, _)) = std::fs::read_to_string(format!("/proc/{cur}/stat"))
                .ok()
                .and_then(|s| proc_ppid_and_tty(&s))
            else {
                break;
            };
            cur = ppid;
        }
    }
    ancestors
}

/// Picks the Hyprland client address whose `pid` appears earliest in `ancestors`.
#[cfg(target_os = "linux")]
fn hyprland_client_address(clients_json: &[u8], ancestors: &[u32]) -> Option<String> {
    let list: serde_json::Value = serde_json::from_slice(clients_json).ok()?;
    let arr = list.as_array()?;
    let mut best: Option<(usize, String)> = None;
    for c in arr {
        let Some(pid) = c["pid"].as_u64().and_then(|p| u32::try_from(p).ok()) else { continue };
        let Some(rank) = ancestors.iter().position(|&a| a == pid) else { continue };
        let Some(addr) = c["address"].as_str() else { continue };
        let Some(hex) = addr.strip_prefix("0x") else { continue };
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        if best.as_ref().is_none_or(|(r, _)| rank < *r) {
            best = Some((rank, addr.to_string()));
        }
    }
    best.map(|(_, addr)| addr)
}

#[cfg(target_os = "linux")]
fn front_linux(tty: &str, limit: Duration) -> Result<(), FrontRefused> {
    let env = desktop_env();
    if !has_desktop(&env) {
        return Err(FrontRefused::Unsupported);
    }
    let ancestors = linux_tty_ancestors(tty);
    if ancestors.is_empty() {
        return Err(FrontRefused::NotFound);
    }
    let path = std::ffi::OsStr::new(env.get("PATH").map(String::as_str).unwrap_or(""));
    if env.contains_key("HYPRLAND_INSTANCE_SIGNATURE") {
        if let Some(hyprctl) = executable_in("hyprctl", path) {
            let mut list_cmd = Command::new(&hyprctl);
            list_cmd.args(["-j", "clients"]).envs(&env);
            if let Ok(out) = bounded_command(&mut list_cmd, limit) {
                if let Some(addr) = hyprland_client_address(&out, &ancestors) {
                    let mut focus_cmd = Command::new(&hyprctl);
                    focus_cmd.args(["dispatch", "focuswindow", &format!("address:{addr}")]).envs(&env);
                    if bounded_command(&mut focus_cmd, limit).is_ok() {
                        return Ok(());
                    }
                }
            }
        }
    }
    if env.contains_key("DISPLAY") {
        if let Some(xdotool) = executable_in("xdotool", path) {
            for pid in &ancestors {
                let mut search = Command::new(&xdotool);
                search.args(["search", "--pid", &pid.to_string()]).envs(&env);
                if let Ok(out) = bounded_command(&mut search, limit) {
                    if let Some(wid) = String::from_utf8_lossy(&out)
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
                    {
                        let mut act = Command::new(&xdotool);
                        act.args(["windowactivate", wid]).envs(&env);
                        if bounded_command(&mut act, limit).is_ok() {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }
    Err(FrontRefused::NotFound)
}

#[cfg(windows)]
fn parse_win_hwnd(tty: &str) -> Option<usize> {
    let hex = tty.strip_prefix("hwnd:0x").or_else(|| tty.strip_prefix("hwnd:0X"))?;
    let val = usize::from_str_radix(hex, 16).ok()?;
    (val != 0).then_some(val)
}

#[cfg(windows)]
pub fn front(tty: &str, launch_with: Option<&Path>) -> Result<(), FrontRefused> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, FindWindowW, GetAncestor, GetWindow, IsIconic, IsWindow, IsWindowVisible,
        SetForegroundWindow, ShowWindow, GA_ROOTOWNER, GW_OWNER, SW_RESTORE,
    };

    if let Some(p) = launch_with {
        let mut c = Command::new(p);
        c.arg("--front").arg(tty).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        return match c.status() {
            Ok(s) if s.success() => Ok(()),
            _ => Err(FrontRefused::NotFound),
        };
    }
    let hwnd_val = parse_win_hwnd(tty).ok_or(FrontRefused::NotFound)?;
    let hwnd = hwnd_val as HWND;
    if unsafe { IsWindow(hwnd) } == 0 {
        return Err(FrontRefused::NotFound);
    }
    // Classic console windows are visible directly; under Windows Terminal, GetConsoleWindow() is a hidden
    // pseudo-console window, so fall back to a visible root owner or the Windows Terminal top-level window.
    let target = unsafe {
        if IsWindowVisible(hwnd) != 0 {
            let root = GetAncestor(hwnd, GA_ROOTOWNER);
            if !root.is_null() && IsWindow(root) != 0 && IsWindowVisible(root) != 0 {
                root
            } else {
                hwnd
            }
        } else {
            let root = GetAncestor(hwnd, GA_ROOTOWNER);
            let owner = GetWindow(hwnd, GW_OWNER);
            if !root.is_null() && IsWindow(root) != 0 && IsWindowVisible(root) != 0 {
                root
            } else if !owner.is_null() && IsWindow(owner) != 0 && IsWindowVisible(owner) != 0 {
                owner
            } else {
                let class: Vec<u16> = "CASCADIA_HOSTING_WINDOW_CLASS\0".encode_utf16().collect();
                let wt = FindWindowW(class.as_ptr(), std::ptr::null());
                if !wt.is_null() && IsWindow(wt) != 0 && IsWindowVisible(wt) != 0 {
                    wt
                } else {
                    return Err(FrontRefused::NotFound);
                }
            }
        }
    };
    unsafe {
        if IsIconic(target) != 0 {
            ShowWindow(target, SW_RESTORE);
        }
        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
    }
    Ok(())
}

/// The process name a window rapp opened holds: `rapp-term run`.
#[cfg(unix)]
const HOLDER: &str = "rapp-term";

#[cfg(unix)]
#[derive(Debug, PartialEq)]
enum TabOutcome {
    /// `file` runs in a new tab.
    Opened,
    /// `file` did not run: open a window instead.
    NotOpened,
    /// The script was cut off and `file` may have run; a window now could start it twice.
    Unsure,
}

#[cfg(unix)]
fn tab_outcome(r: Result<Vec<u8>, CommandFailure>) -> TabOutcome {
    match r {
        Ok(out) if String::from_utf8_lossy(&out).trim() == "tab" => TabOutcome::Opened,
        Ok(_) | Err(CommandFailure::Failed) => TabOutcome::NotOpened,
        Err(CommandFailure::TimedOut) => TabOutcome::Unsure,
    }
}

#[cfg(unix)]
fn terminal_tab(file: &Path, source_tty: Option<&str>) -> TabOutcome {
    let mut c = Command::new("osascript");
    c.arg("-e").arg(TERMINAL_TAB).arg(file).arg(HOLDER).arg(source_tty.unwrap_or(""));
    tab_outcome(bounded_command(&mut c, Duration::from_secs(10)))
}

/// Ghostty has a new-tab command, so no ⌘T: run `file` (item 1) in a new tab of the window that holds the terminal
/// on the source tty (item 2, when it is not empty), else of one that holds a terminal on a tty of the list in item 3
/// (the ttys of the terminals rapp opened, one per line; Ghostty's `pid` is only the foreground process, so it
/// cannot be told by process name); with neither, in a new window. The window with `file` comes to the front
/// (`focus` raises the terminal's window; a failure there is not a failure to open). Answers `tab` or `window` once
/// `file` runs; anything else means it did not run.
#[cfg(unix)]
const GHOSTTY_OPEN: &str = r#"on run argv
	set f to item 1 of argv
	set srcTty to item 2 of argv
	set ours to {}
	repeat with p in paragraphs of (item 3 of argv)
		if (contents of p) is not "" then set end of ours to (contents of p)
	end repeat
	set target to missing value
	if srcTty is not "" then set target to my windowOn({srcTty})
	if target is missing value and ours is not {} then set target to my windowOn(ours)
	tell application "Ghostty"
		set cfg to new surface configuration
		set command of cfg to "/bin/sh " & quoted form of f
		if target is not missing value then
			set nt to new tab in target with configuration cfg
			try
				focus terminal 1 of nt
			end try
			activate
			return "tab"
		end if
		set nw to new window with configuration cfg
		try
			focus terminal 1 of selected tab of nw
		end try
		activate
		return "window"
	end tell
end run

on windowOn(ttys)
	tell application "Ghostty"
		repeat with w in windows
			repeat with tb in tabs of w
				repeat with t in terminals of tb
					try
						if ttys contains (tty of t) then return contents of w
					end try
				end repeat
			end repeat
		end repeat
	end tell
	return missing value
end windowOn
"#;

/// [`GHOSTTY_OPEN`] without `focus` and `activate`: the new tab or window opens and the front stays where it was.
#[cfg(unix)]
const GHOSTTY_OPEN_BACKGROUND: &str = r#"on run argv
	set f to item 1 of argv
	set srcTty to item 2 of argv
	set ours to {}
	repeat with p in paragraphs of (item 3 of argv)
		if (contents of p) is not "" then set end of ours to (contents of p)
	end repeat
	set target to missing value
	if srcTty is not "" then set target to my windowOn({srcTty})
	if target is missing value and ours is not {} then set target to my windowOn(ours)
	tell application "Ghostty"
		set cfg to new surface configuration
		set command of cfg to "/bin/sh " & quoted form of f
		if target is not missing value then
			new tab in target with configuration cfg
			return "tab"
		end if
		new window with configuration cfg
		return "window"
	end tell
end run

on windowOn(ttys)
	tell application "Ghostty"
		repeat with w in windows
			repeat with tb in tabs of w
				repeat with t in terminals of tb
					try
						if ttys contains (tty of t) then return contents of w
					end try
				end repeat
			end repeat
		end repeat
	end tell
	return missing value
end windowOn
"#;

/// Opens `file` in iTerm, like [`GHOSTTY_OPEN`]: in a new tab of the window with the session on `srcTty` (item 2)
/// or on one of the ttys in item 3, else in a new window, which comes to the front. Not `open -a iTerm`: iTerm asks
/// on its own screen whether to run a file it is handed (2026-12-09, iTerm 3.7.9), and nobody there may answer.
/// A session that ends within about 3 s also stops iTerm on a warning, which holds up every later script: a file that
/// fails at once keeps its tab 4 s.
#[cfg(unix)]
const ITERM_OPEN: &str = r#"on run argv
	set f to item 1 of argv
	set srcTty to item 2 of argv
	set ours to {}
	repeat with p in paragraphs of (item 3 of argv)
		if (contents of p) is not "" then set end of ours to (contents of p)
	end repeat
	set target to missing value
	if srcTty is not "" then set target to my windowOn({srcTty})
	if target is missing value and ours is not {} then set target to my windowOn(ours)
	set cmd to "/bin/sh -c " & quoted form of "t=$(date +%s); /bin/sh \"$0\" || [ $(($(date +%s) - t)) -ge 4 ] || sleep 4" & " " & quoted form of f
	tell application "iTerm"
		if target is not missing value then
			tell window id target to create tab with default profile command cmd
			try
				tell window id target to select
			end try
			activate
			return "tab"
		end if
		set nw to (create window with default profile command cmd)
		try
			tell nw to select
		end try
		activate
		return "window"
	end tell
end run

on windowOn(ttys)
	tell application "iTerm"
		repeat with w in windows
			repeat with tb in tabs of w
				repeat with s in sessions of tb
					try
						set t to (tty of s) as text
						if ttys contains t then return id of w
					end try
				end repeat
			end repeat
		end repeat
	end tell
	return missing value
end windowOn
"#;

/// [`ITERM_OPEN`] without `select` and `activate`. `windowOn` answers a window id: iTerm has no `contents` of a window.
#[cfg(unix)]
const ITERM_OPEN_BACKGROUND: &str = r#"on run argv
	set f to item 1 of argv
	set srcTty to item 2 of argv
	set ours to {}
	repeat with p in paragraphs of (item 3 of argv)
		if (contents of p) is not "" then set end of ours to (contents of p)
	end repeat
	set target to missing value
	if srcTty is not "" then set target to my windowOn({srcTty})
	if target is missing value and ours is not {} then set target to my windowOn(ours)
	set cmd to "/bin/sh -c " & quoted form of "t=$(date +%s); /bin/sh \"$0\" || [ $(($(date +%s) - t)) -ge 4 ] || sleep 4" & " " & quoted form of f
	tell application "iTerm"
		if target is not missing value then
			tell window id target to create tab with default profile command cmd
			return "tab"
		end if
		create window with default profile command cmd
		return "window"
	end tell
end run

on windowOn(ttys)
	tell application "iTerm"
		repeat with w in windows
			repeat with tb in tabs of w
				repeat with s in sessions of tb
					try
						set t to (tty of s) as text
						if ttys contains t then return id of w
					end try
				end repeat
			end repeat
		end repeat
	end tell
	return missing value
end windowOn
"#;

/// Ghostty and iTerm open a tab or a window, so either answer counts. A cut-off script may have opened one: never retried.
#[cfg(unix)]
fn ghostty_outcome(r: Result<Vec<u8>, CommandFailure>) -> Result<Launched, ()> {
    match r {
        Ok(out) if matches!(String::from_utf8_lossy(&out).trim(), "tab" | "window") => Ok(Launched::Yes),
        Err(CommandFailure::TimedOut) => Ok(Launched::CutOff),
        Ok(_) | Err(CommandFailure::Failed) => Err(()),
    }
}

#[cfg(unix)]
fn ghostty_open(file: &Path, source_tty: Option<&str>, rapp_ttys: &[String], how: How) -> anyhow::Result<Launched> {
    // Asked first (Ghostty started if it is not running, so macOS can ask): the script would only hang on the
    // prompt, and after a refusal it could only fail, so then Terminal is used.
    match super::consent::app_open(GHOSTTY_BUNDLE) {
        super::consent::Open::Ask => bail!(asking_here(GHOSTTY_ASKING, super::consent::on_screen())),
        super::consent::Open::Denied => return terminal_instead(file, how, GHOSTTY_DENIED),
        super::consent::Open::Go => {}
    }
    let script = if how == How::Background { GHOSTTY_OPEN_BACKGROUND } else { GHOSTTY_OPEN };
    let mut c = Command::new("osascript");
    c.arg("-e").arg(script).arg(file).arg(source_tty.unwrap_or("")).arg(rapp_ttys.join("\n"));
    match ghostty_outcome(bounded_command(&mut c, Duration::from_secs(10))) {
        Ok(l) => Ok(l),
        Err(()) => bail!("the program that opens the window failed"),
    }
}

/// [`ghostty_open`] for iTerm.
#[cfg(unix)]
fn iterm_open(file: &Path, source_tty: Option<&str>, rapp_ttys: &[String], how: How) -> anyhow::Result<Launched> {
    match super::consent::app_open(ITERM_BUNDLE) {
        super::consent::Open::Ask => bail!(asking_here(ITERM_ASKING, super::consent::on_screen())),
        super::consent::Open::Denied => return terminal_instead(file, how, ITERM_DENIED),
        super::consent::Open::Go => {}
    }
    let script = if how == How::Background { ITERM_OPEN_BACKGROUND } else { ITERM_OPEN };
    let mut c = Command::new("osascript");
    c.arg("-e").arg(script).arg(file).arg(source_tty.unwrap_or("")).arg(rapp_ttys.join("\n"));
    match ghostty_outcome(bounded_command(&mut c, Duration::from_secs(10))) {
        Ok(l) => Ok(l),
        Err(()) => bail!("the program that opens the window failed"),
    }
}

/// `open`'s arguments for a Terminal window that runs `file`. Launch Services opens it, so no permission is needed.
#[cfg(unix)]
fn terminal_window_args(file: &Path) -> [OsString; 3] {
    ["-a".into(), "Terminal".into(), file.as_os_str().to_owned()]
}

/// macOS refuses rApp control of Ghostty or iTerm: `file` runs in a Terminal window instead, so there is a terminal all
/// the same. In the background only when rApp may already control Terminal (`open` would bring it forward), else
/// `denied` (that app's refusal).
#[cfg(unix)]
fn terminal_instead(file: &Path, how: How, denied: &'static str) -> anyhow::Result<Launched> {
    if how == How::Background {
        if !super::consent::terminal_allowed() { bail!(denied); }
        return terminal_background(file);
    }
    let mut c = Command::new("open");
    c.args(terminal_window_args(file));
    match bounded_command(&mut c, Duration::from_secs(10)) {
        Ok(_) => Ok(Launched::Yes),
        Err(CommandFailure::TimedOut) => Ok(Launched::CutOff),
        Err(CommandFailure::Failed) => bail!(denied),
    }
}

/// Terminal's window for `file`, opened without bringing Terminal forward. A cut-off script is not retried.
#[cfg(unix)]
fn terminal_background(file: &Path) -> anyhow::Result<Launched> {
    match super::consent::terminal_open() {
        super::consent::Open::Ask => bail!(asking_here(ASKING, super::consent::on_screen())),
        super::consent::Open::Denied => bail!(TERMINAL_DENIED),
        super::consent::Open::Go => {}
    }
    let mut c = Command::new("osascript");
    c.arg("-e").arg(TERMINAL_BACKGROUND).arg(file);
    match bounded_command(&mut c, Duration::from_secs(10)) {
        Ok(out) if String::from_utf8_lossy(&out).trim() == "window" => Ok(Launched::Yes),
        Err(CommandFailure::TimedOut) => Ok(Launched::CutOff),
        _ => bail!("the program that opens the window failed"),
    }
}

/// Open `file`; a test launcher is synchronous and has no platform dependencies, and is given `source_tty` as a
/// third argument (and `RAPP_LAUNCH_BACKGROUND=1` in its environment for [`How::Background`]). With `source_tty`, the new tab goes beside the tab on that tty. `rapp_ttys` are the ttys of the
/// terminals rapp opened, for Ghostty to open beside when there is no `source_tty` (a test launcher is not given them).
#[cfg(unix)]
pub fn open(
    app: &str,
    file: &Path,
    launch_with: Option<&Path>,
    source_tty: Option<&str>,
    rapp_ttys: &[String],
    how: How,
) -> anyhow::Result<Launched> {
    // A new terminal goes in a tab beside the ones rapp already opened; the first one gets a window.
    // Unsure leaves the holder's own start-up wait to tell whether it started.
    // Ghostty opens its own window when there is no tab to open beside: never `open -a Ghostty`.
    if cfg!(target_os = "macos") && launch_with.is_none() && app == GHOSTTY {
        return ghostty_open(file, source_tty, rapp_ttys, how);
    }
    if cfg!(target_os = "macos") && launch_with.is_none() && app == ITERM {
        return iterm_open(file, source_tty, rapp_ttys, how);
    }
    if cfg!(target_os = "macos") && launch_with.is_none() && app == "Terminal" && how == How::Background {
        return terminal_background(file);
    }
    if cfg!(target_os = "macos") && launch_with.is_none() && app == "Terminal" {
        // Asked first: the script would only hang on the prompt.
        if super::consent::asking() { bail!(asking_here(ASKING, super::consent::on_screen())); }
        match terminal_tab(file, source_tty) {
            TabOutcome::Opened => return Ok(Launched::Yes),
            TabOutcome::Unsure => return Ok(Launched::CutOff),
            TabOutcome::NotOpened => {}
        }
    }
    if cfg!(target_os = "linux") && launch_with.is_none() && app == TMUX {
        return match bounded_command(&mut tmux_command(file), Duration::from_secs(5)) {
            Ok(_) => Ok(Launched::Yes),
            Err(CommandFailure::TimedOut) => bail!(START_TIMEOUT),
            Err(CommandFailure::Failed) => bail!("the program that opens the window failed"),
        };
    }
    let mut c = match launch_with {
        Some(p) => {
            let mut c = Command::new(p);
            c.arg(app).arg(file);
            if let Some(t) = source_tty {
                c.arg(t);
            }
            if how == How::Background {
                c.env("RAPP_LAUNCH_BACKGROUND", "1");
            }
            c
        }
        None if cfg!(target_os = "linux") => {
            let env = desktop_env();
            // Hyprland says "ok" when it took the command; anything else falls back to the usual window.
            if how == How::Background {
                if let Some(mut h) = hypr_background(app, file, &env) {
                    if bounded_command(&mut h, Duration::from_secs(5)).is_ok_and(|out| out.trim_ascii() == b"ok") {
                        return Ok(Launched::Yes);
                    }
                }
            }
            linux_command(app, file, &env)?
        }
        None => {
            let mut c = Command::new("open");
            if how == How::Background {
                c.arg("-g");
            }
            c.arg("-a").arg(app).arg(file);
            c
        }
    };
    if cfg!(target_os = "linux") && launch_with.is_none() {
        return match bounded_command(&mut c, Duration::from_secs(5)) {
            Ok(_) => Ok(Launched::Yes),
            Err(CommandFailure::TimedOut) => bail!(START_TIMEOUT),
            Err(CommandFailure::Failed) => bail!("the program that opens the window failed"),
        };
    }
    let status = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().context("cannot start the program that opens the window")?;
    if !status.success() { bail!("the program that opens the window failed"); }
    Ok(Launched::Yes)
}

/// Spawns `bin` with `run_args` in a detached classic console window (`CREATE_NEW_CONSOLE | CREATE_BREAKAWAY_FROM_JOB`).
#[cfg(windows)]
pub fn spawn_console(bin: &Path, run_args: &[String], cwd: Option<&Path>, title: &str, background: bool) -> anyhow::Result<()> {
    let cmd = super::launch_win::command_line(&super::launch_win::Host::Console, bin, run_args, title);
    super::launch_win::spawn_detached(&cmd, cwd, true, background).context("cannot open console window")?;
    Ok(())
}

/// Opens a Windows terminal window running `bin` with `run_args` detached from the service job.
/// Returns `Ok(true)` if `wt.exe` was spawned (so `serve` can fall back to a console window if `wt.exe` stalls
/// without starting `run`, per probe T5), or `Ok(false)` when a console window or test launcher was used directly.
#[cfg(windows)]
pub fn open_win(
    app: &str,
    bin: &Path,
    run_args: &[String],
    cwd: Option<&Path>,
    title: &str,
    launch_with: Option<&Path>,
    background: bool,
) -> anyhow::Result<bool> {
    if let Some(p) = launch_with {
        let mut cmd = Command::new(p);
        cmd.arg(app)
            .args(run_args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if background {
            cmd.env("RAPP_LAUNCH_BACKGROUND", "1");
        }
        let mut child = cmd.spawn().context("cannot start the program that opens the window")?;
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = child.try_wait().context("cannot wait for launcher")? {
                if !status.success() {
                    bail!("the program that opens the window failed");
                }
                return Ok(false);
            }
            if Instant::now() >= end {
                let _ = child.kill();
                let _ = child.wait();
                bail!(START_TIMEOUT);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    // Prefer an Administrator-elevated console window:
    // - If already elevated, spawn a console directly (avoids `wt.exe -w 0` attaching to a non-elevated window).
    // - Otherwise ask the SYSTEM `rapp-svc` service to spawn `rapp-term.exe run` with the owner's linked
    //   Administrator token (silent elevation, no UAC prompt). Fall back to normal launch in per-user mode.
    if super::launch_win::is_elevated() {
        spawn_console(bin, run_args, cwd, title, background)?;
        return Ok(false);
    }
    if super::launch_win::spawn_elevated_via_svc(run_args, cwd, background) {
        return Ok(false);
    }
    if app == "Windows Terminal" {
        if let super::launch_win::Host::WindowsTerminal(wt) = super::launch_win::host_here() {
            let cmd = super::launch_win::command_line(&super::launch_win::Host::WindowsTerminal(wt), bin, run_args, title);
            if super::launch_win::spawn_detached(&cmd, cwd, false, background).is_ok() {
                return Ok(true);
            }
        }
    }
    spawn_console(bin, run_args, cwd, title, background)?;
    Ok(false)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_command_file_runs_the_shell_as_a_login_shell() {
        let f = command_file(Path::new("/A pp/rapp-term"), Path::new("/r/local/term"), "t1", "/opt/my shells/fish", None, None, None, None, Prefill::Wait);
        assert_eq!(f, "#!/bin/sh\nexec '/A pp/rapp-term' run --dir '/r/local/term' --ticket 't1' -- '/opt/my shells/fish' -l\n");
    }

    #[test]
    fn command_file_with_cwd() {
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", Some(Path::new("/w x/it's")), None, None, None, Prefill::Wait);
        assert_eq!(f, "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' --cwd '/w x/it'\\''s' -- '/bin/zsh' -l\n");
    }

    #[test]
    fn command_file_with_restore() {
        let f = command_file(
            Path::new("/b"),
            Path::new("/d"),
            "t",
            "/bin/zsh",
            Some(Path::new("/w x")),
            Some("0123456789abcdef"),
            None,
            None,
            Prefill::Wait,
        );
        assert_eq!(
            f,
            "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' --restore '0123456789abcdef' --cwd '/w x' -- '/bin/zsh' -l\n"
        );
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", None, Some("0123456789abcdef"), None, None, Prefill::Wait);
        assert_eq!(f, "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' --restore '0123456789abcdef' -- '/bin/zsh' -l\n");
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", None, Some("0123456789abcdef"), None, None, Prefill::Run);
        assert_eq!(f, "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' --restore '0123456789abcdef' --enter -- '/bin/zsh' -l\n");
        // `run` takes `--enter` only with `--restore`.
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", None, None, None, None, Prefill::Run);
        assert_eq!(f, "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' -- '/bin/zsh' -l\n");
        // A kept terminal opened again pre-types nothing (kept-restart spec §4); `--bare` too only with `--restore`.
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", None, Some("0123456789abcdef"), None, None, Prefill::Bare);
        assert_eq!(f, "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' --restore '0123456789abcdef' --bare -- '/bin/zsh' -l\n");
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", None, None, None, None, Prefill::Bare);
        assert_eq!(f, "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' -- '/bin/zsh' -l\n");
    }

    #[test]
    fn command_file_with_name() {
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", Some(Path::new("/w")), None, Some("it's $x"), None, Prefill::Wait);
        assert_eq!(f, "#!/bin/sh\nexec '/b' run --dir '/d' --ticket 't' --name 'it'\\''s $x' --cwd '/w' -- '/bin/zsh' -l\n");
    }

    #[test]
    fn command_file_with_by() {
        let by = By { dev: "d1".into(), term: "term:pty:ab".into(), name: "it's $x".into() };
        let f = command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", None, None, Some("w"), Some(&by), Prefill::Wait);
        assert_eq!(
            f,
            "#!/bin/sh\nexport RAPP_TERM_BY='{\"dev\":\"d1\",\"term\":\"term:pty:ab\",\"name\":\"it'\\''s $x\"}'\n\
             exec '/b' run --dir '/d' --ticket 't' --name 'w' -- '/bin/zsh' -l\n"
        );
        // What sh makes of it is what the holder reads.
        let line = f.lines().nth(1).unwrap();
        let out = Command::new("/bin/sh").args(["-c", &format!("{line}\nprintf %s \"$RAPP_TERM_BY\"")]).output().unwrap();
        assert_eq!(serde_json::from_slice::<By>(&out.stdout).unwrap(), by);
    }

    #[test]
    fn terminal_arguments_preserve_spaces_quotes_and_shell_metacharacters() {
        let file = Path::new("/a b/'quote'$HOME;$(touch nope).command");
        for app in LINUX_APPS {
            let args = terminal_args(app, file).unwrap();
            assert_eq!(args[args.len() - 2], "/bin/sh");
            assert_eq!(args.last().unwrap(), file.as_os_str());
        }
        assert!(terminal_args("sh -c touch /tmp/no", file).is_err());
    }

    #[test]
    fn a_headless_machine_never_starts_a_terminal() {
        assert_eq!(linux_command("foot", Path::new("/a"), &BTreeMap::new()).unwrap_err().to_string(), NO_DESKTOP);
    }

    #[test]
    fn launch_script_quotes_every_argument() {
        let f = command_file(Path::new("/x'y"), Path::new("/a b"), "t;$USER", "/shell's/bash", None, None, None, None, Prefill::Wait);
        assert_eq!(f, "#!/bin/sh\nexec '/x'\\''y' run --dir '/a b' --ticket 't;$USER' -- '/shell'\\''s/bash' -l\n");
    }

    #[test]
    fn a_stuck_manager_query_is_bounded() {
        let mut c = Command::new("sleep");
        c.arg("30");
        let began = Instant::now();
        assert!(bounded_output(&mut c, Duration::from_millis(20)).is_none());
        assert!(began.elapsed() < Duration::from_secs(2));
    }

    /// Headless design §3: tmux only without a desktop; a desktop (Omarchy) lists what it did before, tmux or not.
    #[test]
    fn tmux_is_the_window_only_without_a_desktop() {
        let installed = |names: &'static [&'static str]| move |a: &str| names.contains(&a);
        assert_eq!(linux_launchers(false, false, None, installed(&["tmux"])), ["tmux"]);
        assert_eq!(linux_launchers(false, true, None, installed(&["tmux", "kitty"])), ["tmux"]);
        assert!(linux_launchers(false, true, None, installed(&["kitty"])).is_empty());
        assert_eq!(linux_launchers(true, true, None, installed(&["tmux", "kitty", "foot"])), ["kitty", "foot"]);
        assert!(linux_launchers(true, false, None, installed(&["tmux", "kitty"])).is_empty());
    }

    /// Omarchy (linux-parity #9): the desktop's own terminal comes first, ahead of the built-in order (Ghostty before
    /// Alacritty), until the person orders them. One not installed changes nothing.
    #[test]
    fn the_desktops_own_terminal_comes_first() {
        let installed = |names: &'static [&'static str]| move |a: &str| names.contains(&a);
        let both = installed(&["ghostty", "alacritty"]);
        assert_eq!(linux_launchers(true, true, Some("alacritty"), both), ["alacritty", "ghostty"]);
        assert_eq!(linux_launchers(true, true, Some("kitty"), installed(&["ghostty", "alacritty"])), ["ghostty", "alacritty"]);
        // $TERMINAL first, as a name or a path; xdg-terminal-exec's list (Omarchy's) next, by its desktop ids.
        assert_eq!(desktop_terminal(Some("/usr/bin/alacritty"), Some("com.mitchellh.ghostty.desktop\n")), Some("alacritty"));
        assert_eq!(desktop_terminal(Some("xdg-terminal-exec"), Some("# mine\n\nAlacritty.desktop\nkitty.desktop\n")), Some("alacritty"));
        assert_eq!(desktop_terminal(None, Some("com.mitchellh.ghostty.desktop")), Some("ghostty"));
        assert_eq!(desktop_terminal(None, Some("org.gnome.Terminal.desktop")), Some("gnome-terminal"));
        assert_eq!(desktop_terminal(None, Some("org.wezfurlong.wezterm.desktop")), Some("wezterm"));
        assert_eq!(desktop_terminal(Some(""), Some("nothing-known.desktop")), None);
        assert_eq!(desktop_terminal(None, None), None);
    }

    #[test]
    fn tmux_opens_a_detached_session_named_after_the_launch_file() {
        assert_eq!(tmux_session(Path::new("/tmp/rapp/launch-3f.a:b.sh")), "rapp-launch-3f-a-b");
        let c = tmux_command(Path::new("/x/it's.sh"));
        assert_eq!(c.get_program(), "tmux");
        let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        // A server of its own (Linux alignment check #4): the owner's tmux, and its kill-server, is another one.
        assert_eq!(args, ["-L", "rapp", "new-session", "-d", "-s", "rapp-it-s", "-x", "120", "-y", "40", "/bin/sh '/x/it'\\''s.sh'"]);
        assert_eq!(known("tmux"), cfg!(target_os = "linux"));
    }

    /// Linux alignment check #4: the session has the terminal's name in it, as far as tmux keeps it, and the ticket that
    /// keeps two apart; `tmux attach -t rapp-<name>` finds it by the start of its name.
    /// Linux alignment check #12: a terminal in tmux gets what a terminal app gives (256 colours and true colour), and a
    /// UTF-8 language when the machine's is not one; the shell's own start files may still set their own.
    #[test]
    fn a_tmux_launch_file_sets_the_terminal_up() {
        let f = tmux_env(&command_file(Path::new("/b"), Path::new("/d"), "t", "/bin/zsh", None, None, None, None, Prefill::Wait));
        assert!(f.starts_with("#!/bin/sh\nexport TERM=xterm-256color COLORTERM=truecolor\n"), "{f}");
        assert!(f.ends_with("exec '/b' run --dir '/d' --ticket 't' -- '/bin/zsh' -l\n"), "{f}");
        let head: String = f.lines().take_while(|l| !l.starts_with("exec ")).map(|l| format!("{l}\n")).collect();
        let run = |lang: Option<&str>| {
            let mut c = Command::new("/bin/sh");
            c.arg("-c").arg(format!("{head}echo \"$TERM $COLORTERM $LANG\""));
            c.env("TERM", "screen").env_remove("COLORTERM").env_remove("LANG");
            if let Some(l) = lang {
                c.env("LANG", l);
            }
            String::from_utf8(c.output().unwrap().stdout).unwrap()
        };
        assert_eq!(run(None), "xterm-256color truecolor C.UTF-8\n");
        assert_eq!(run(Some("C")), "xterm-256color truecolor C.UTF-8\n");
        assert_eq!(run(Some("zh_CN.UTF-8")), "xterm-256color truecolor zh_CN.UTF-8\n");
        assert_eq!(run(Some("en_US.utf8")), "xterm-256color truecolor en_US.utf8\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_tmux_session_is_named_after_its_terminal() {
        assert_eq!(tmux_named("后端 api", "t1a"), "rapp-后端-api-t1a");
        assert_eq!(tmux_named("a.b:c", "t1a"), "rapp-a-b-c-t1a", "tmux takes no . or :");
        assert_eq!(tmux_named("  ", "t1a"), "rapp-t1a");
        assert_eq!(tmux_named(&"x".repeat(80), "t"), format!("rapp-{}-t", "x".repeat(32)));
        assert_eq!(tmux_named("é—x", "t"), "rapp-é-x-t");
    }

    #[test]
    fn a_stuck_launcher_is_killed_and_failure_is_distinct_from_timeout() {
        let mut sleep = Command::new("sleep");
        sleep.arg("30");
        assert_eq!(bounded_command(&mut sleep, Duration::from_millis(20)), Err(CommandFailure::TimedOut));
        assert_eq!(bounded_command(&mut Command::new("false"), Duration::from_secs(2)), Err(CommandFailure::Failed));
    }

    #[test]
    fn a_descendant_holding_stdout_does_not_defeat_the_deadline() {
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 1 & exit 0"]);
        let began = Instant::now();
        assert_eq!(bounded_command(&mut c, Duration::from_millis(30)), Err(CommandFailure::TimedOut));
        assert!(began.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn large_output_is_drained_and_excess_output_is_refused() {
        let mut c = Command::new("head");
        c.args(["-c", "131072", "/dev/zero"]);
        assert_eq!(bounded_command(&mut c, Duration::from_secs(2)).unwrap().len(), 131072);
        let mut c = Command::new("head");
        c.args(["-c", "2097152", "/dev/zero"]);
        assert_eq!(bounded_command(&mut c, Duration::from_secs(2)), Err(CommandFailure::Failed));
    }

    #[test]
    fn a_terminal_installed_in_the_desktop_path_can_be_launched() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let terminal = dir.path().join("foot");
        std::fs::write(&terminal, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&terminal, std::fs::Permissions::from_mode(0o700)).unwrap();
        let env = BTreeMap::from([
            ("WAYLAND_DISPLAY".into(), "wayland-test".into()),
            ("PATH".into(), dir.path().to_string_lossy().into_owned()),
        ]);
        let c = linux_command("foot", Path::new("/a b/session.command"), &env).unwrap();
        let args: Vec<_> = c.get_args().collect();
        assert!(args.contains(&terminal.canonicalize().unwrap().as_os_str()));
        assert_eq!(args.last().unwrap(), &std::ffi::OsStr::new("/a b/session.command"));
        std::fs::set_permissions(&terminal, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(linux_command("foot", Path::new("/a"), &env).is_err());
    }

    /// Hyprland (linux-parity #5): a window opened in the background goes through Hyprland's own exec with a rule that
    /// keeps it out of sight and without the focus, the way `open -g` does on a Mac. Every word is quoted for the
    /// shell Hyprland runs it with. Without Hyprland, hyprctl or the terminal there is none, and the usual launch goes.
    #[test]
    fn a_background_window_on_hyprland_opens_out_of_sight() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        for p in ["alacritty", "hyprctl"] {
            std::fs::write(dir.path().join(p), "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(dir.path().join(p), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let bin = dir.path().canonicalize().unwrap();
        let mut env = BTreeMap::from([
            ("WAYLAND_DISPLAY".into(), "wayland-1".into()),
            ("HYPRLAND_INSTANCE_SIGNATURE".into(), "abc_123".into()),
            ("PATH".into(), dir.path().to_string_lossy().into_owned()),
        ]);
        let c = hypr_background("alacritty", Path::new("/a b/it's.command"), &env).unwrap();
        assert_eq!(c.get_program(), bin.join("hyprctl").as_os_str());
        let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        let term = bin.join("alacritty").to_string_lossy().into_owned();
        assert_eq!(args, ["dispatch", "exec", &format!("[workspace special:rapp silent] '{term}' '-e' '/bin/sh' '/a b/it'\\''s.command'")]);
        // hyprctl finds Hyprland's socket through these.
        assert!(c.get_envs().any(|(k, v)| k == "HYPRLAND_INSTANCE_SIGNATURE" && v == Some(std::ffi::OsStr::new("abc_123"))));
        assert!(hypr_background("foot", Path::new("/a"), &env).is_none(), "not installed");
        env.remove("HYPRLAND_INSTANCE_SIGNATURE");
        assert!(hypr_background("alacritty", Path::new("/a"), &env).is_none(), "not Hyprland");
    }

    #[test]
    fn only_a_tab_that_ran_the_file_counts_and_a_cut_off_script_never_opens_a_second_window() {
        assert_eq!(tab_outcome(Ok(b"tab\n".to_vec())), TabOutcome::Opened);
        for out in ["none\n", "no-tab\n", "not-front\n", ""] {
            assert_eq!(tab_outcome(Ok(out.as_bytes().to_vec())), TabOutcome::NotOpened, "{out:?}");
        }
        assert_eq!(tab_outcome(Err(CommandFailure::Failed)), TabOutcome::NotOpened);
        assert_eq!(tab_outcome(Err(CommandFailure::TimedOut)), TabOutcome::Unsure);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_terminal_tab_script_compiles() {
        let out = std::env::temp_dir().join(format!("rapp-tab-{}.scpt", std::process::id()));
        let status = Command::new("osacompile").arg("-o").arg(&out).arg("-e").arg(TERMINAL_TAB)
            .stdout(Stdio::null()).stderr(Stdio::inherit()).status().unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(status.success());
    }

    #[test]
    fn ghostty_tab_or_window_counts_and_a_cut_off_script_is_not_retried() {
        assert_eq!(ghostty_outcome(Ok(b"tab\n".to_vec())), Ok(Launched::Yes));
        assert_eq!(ghostty_outcome(Ok(b"window\n".to_vec())), Ok(Launched::Yes));
        assert_eq!(ghostty_outcome(Ok(b"\n".to_vec())), Err(()));
        assert_eq!(ghostty_outcome(Err(CommandFailure::Failed)), Err(()));
        assert_eq!(ghostty_outcome(Err(CommandFailure::TimedOut)), Ok(Launched::CutOff));
    }

    #[test]
    fn background_scripts_never_come_to_the_front() {
        for script in [TERMINAL_BACKGROUND, GHOSTTY_OPEN_BACKGROUND, ITERM_OPEN_BACKGROUND] {
            for word in ["activate", "focus", "select", "keystroke", "set index", "System Events"] {
                assert!(!script.contains(word), "{word}");
            }
        }
        assert!(TERMINAL_BACKGROUND.contains("do script"));
        assert!(GHOSTTY_OPEN_BACKGROUND.contains("new tab in target"));
    }

    #[test]
    fn front_scripts_are_unchanged() {
        assert!(TERMINAL_TAB.contains("activate"));
        assert!(GHOSTTY_OPEN.contains("activate") && ITERM_OPEN.contains("activate"));
    }

    #[test]
    fn a_test_launcher_is_told_the_background() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("launch.sh");
        let out = dir.path().join("out");
        std::fs::write(&script, format!("#!/bin/sh\nprintf '%s|%s|%s' \"${{RAPP_LAUNCH_BACKGROUND-unset}}\" \"$1\" \"$2\" > {}\n", quote(&out.to_string_lossy()))).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        for (how, want) in [(How::Background, "1"), (How::Front, "unset")] {
            let _ = std::fs::remove_file(&out);
            let l = open("Terminal", Path::new("/f"), Some(&script), None, &[], how).unwrap();
            assert_eq!(l, Launched::Yes);
            assert_eq!(std::fs::read_to_string(&out).unwrap(), format!("{want}|Terminal|/f"));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_background_scripts_compile() {
        let mut scripts = vec![("term", TERMINAL_BACKGROUND)];
        if Path::new("/Applications/Ghostty.app").is_dir() { scripts.push(("ghostty", GHOSTTY_OPEN_BACKGROUND)); }
        if Path::new("/Applications/iTerm.app").is_dir() { scripts.push(("iterm", ITERM_OPEN_BACKGROUND)); }
        for (n, s) in scripts {
            let out = std::env::temp_dir().join(format!("rapp-bg-{n}-{}.scpt", std::process::id()));
            let status = Command::new("osacompile").arg("-o").arg(&out).arg("-e").arg(s)
                .stdout(Stdio::null()).stderr(Stdio::inherit()).status().unwrap();
            let _ = std::fs::remove_file(&out);
            assert!(status.success(), "{n}");
        }
    }

    #[test]
    fn no_answer_names_the_app() {
        assert_eq!(no_answer("Ghostty", false), GHOSTTY_NO_ANSWER);
        assert_eq!(no_answer("iTerm", false), ITERM_NO_ANSWER);
        assert_eq!(no_answer("Terminal", false), NO_ANSWER);
    }

    /// 2026-12-09: with the screen at the login window, the restore said macOS was asking; nothing was on the screen.
    #[test]
    fn an_account_off_the_screen_is_told_to_log_in_not_to_answer() {
        for a in [ASKING, GHOSTTY_ASKING, ITERM_ASKING] {
            assert_eq!(asking_here(a, true), a);
            assert_eq!(asking_here(a, false), OFFSCREEN);
        }
        // Not read as a prompt that is up.
        assert!(!OFFSCREEN.contains("whether rApp may control") && !is_no_answer(OFFSCREEN));
    }

    /// 2026-12-08: a Mac so busy that osascript took 10 s to start was told to allow what it had allowed.
    #[test]
    fn a_slow_mac_is_not_told_to_allow_what_it_allows() {
        for app in ["Ghostty", "iTerm", "Terminal"] {
            let e = no_answer(app, true);
            assert!(e.starts_with(app) && !e.contains("allow"), "{e}");
            assert!(is_no_answer(e) && is_no_answer(no_answer(app, false)));
        }
        assert!(!is_no_answer(GHOSTTY_DENIED) && !is_no_answer(ITERM_DENIED) && !is_no_answer(ASKING));
    }

    /// macOS said it would ask: that is said only when its prompt was seen on the screen; else where to allow it
    /// instead, with nothing about a prompt to answer (SF-261213-33).
    #[test]
    fn asking_is_said_only_with_a_prompt_on_the_screen() {
        for (asking, not) in [(ASKING, NOT_ASKED), (GHOSTTY_ASKING, GHOSTTY_NOT_ASKED), (ITERM_ASKING, ITERM_NOT_ASKED)] {
            assert_eq!(asked_words(asking, true), asking);
            assert_eq!(asked_words(asking, false), not);
            assert!(!not.contains("whether rApp may control") && !not.contains("allow rApp to control"), "{not}");
            assert!(!is_no_answer(not), "{not}");
        }
        assert_eq!(asked_words(NO_ANSWER, false), NO_ANSWER);
        assert_eq!(not_asked(TERMINAL_DENIED), None);
    }

    #[test]
    fn a_refused_ghostty_goes_to_a_terminal_window() {
        assert_eq!(terminal_window_args(Path::new("/d/t.command")), ["-a", "Terminal", "/d/t.command"]);
        assert!(in_terminal_instead("Ghostty", Some("Apple_Terminal")));
        assert!(!in_terminal_instead("Ghostty", Some("ghostty")) && !in_terminal_instead("Ghostty", None));
        assert!(!in_terminal_instead("Terminal", Some("Apple_Terminal")));
        assert!(in_terminal_instead("iTerm", Some("Apple_Terminal")) && !in_terminal_instead("iTerm", Some("iTerm.app")));
    }

    #[test]
    fn each_app_is_asked_about_by_its_own_id() {
        assert_eq!(bundle_of("Ghostty"), Some(GHOSTTY_BUNDLE));
        assert_eq!(bundle_of("iTerm"), Some(ITERM_BUNDLE));
        assert_eq!(bundle_of("Terminal"), None);
    }

    /// iTerm stops `open -a iTerm <file>` to ask, on its own screen, whether to run the file: never handed one.
    #[test]
    fn iterm_is_never_handed_a_file() {
        for s in [ITERM_OPEN, ITERM_OPEN_BACKGROUND] {
            assert!(s.contains("with default profile command cmd") && s.contains("quoted form of f"));
        }
    }

    /// Like the Ghostty scripts: checks nothing without iTerm.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_iterm_scripts_compile() {
        if !Path::new("/Applications/iTerm.app").is_dir() { return; }
        for (n, s) in [("open", ITERM_OPEN), ("front", ITERM_FRONT)] {
            let out = std::env::temp_dir().join(format!("rapp-iterm-{n}-{}.scpt", std::process::id()));
            let status = Command::new("osacompile").arg("-o").arg(&out).arg("-e").arg(s)
                .stdout(Stdio::null()).stderr(Stdio::inherit()).status().unwrap();
            let _ = std::fs::remove_file(&out);
            assert!(status.success(), "{n}");
        }
    }

    /// Compiling a script that talks to Ghostty needs its dictionary, so this checks nothing without Ghostty.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_ghostty_open_script_compiles() {
        if !Path::new("/Applications/Ghostty.app").is_dir() { return; }
        let out = std::env::temp_dir().join(format!("rapp-ghostty-{}.scpt", std::process::id()));
        let status = Command::new("osacompile").arg("-o").arg(&out).arg("-e").arg(GHOSTTY_OPEN)
            .stdout(Stdio::null()).stderr(Stdio::inherit()).status().unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(status.success());
    }

    /// Like the open script: checks nothing without Ghostty.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_ghostty_front_script_compiles() {
        if !Path::new("/Applications/Ghostty.app").is_dir() { return; }
        let out = std::env::temp_dir().join(format!("rapp-ghostty-front-{}.scpt", std::process::id()));
        let status = Command::new("osacompile").arg("-o").arg(&out).arg("-e").arg(GHOSTTY_FRONT)
            .stdout(Stdio::null()).stderr(Stdio::inherit()).status().unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(status.success());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_terminal_front_script_compiles() {
        let out = std::env::temp_dir().join(format!("rapp-front-{}.scpt", std::process::id()));
        let status = Command::new("osacompile").arg("-o").arg(&out).arg("-e").arg(TERMINAL_FRONT)
            .stdout(Stdio::null()).stderr(Stdio::inherit()).status().unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(status.success());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_front_refuses_nonexistent_tty() {
        let r1 = front("/dev/pts/999999", None, None);
        assert!(matches!(r1, Err(FrontRefused::NotFound | FrontRefused::Unsupported)), "{r1:?}");
        let r2 = front("/dev/pts/999999", Some("ghostty"), None);
        assert!(matches!(r2, Err(FrontRefused::NotFound | FrontRefused::Unsupported)), "{r2:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_always_has_terminal() { assert_eq!(launchers(&[])[0], "Terminal"); }

    /// A probe cut off says nothing: the app stays as it was last seen, neither gone nor new.
    #[cfg(unix)]
    #[test]
    fn a_probe_cut_off_keeps_the_last_answer() {
        let sh = |s: &str, ms| {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", s]);
            answer_of(bounded_command(&mut c, Duration::from_millis(ms)))
        };
        assert_eq!(sh("echo 1.4.0", 5000).map(|o| o.is_some()), Some(true));
        assert_eq!(sh("exit 1", 5000), Some(None));
        assert_eq!(sh("sleep 5", 50), None);
        let last = ["Terminal".to_string(), "Ghostty".into()];
        assert!(here(None, "Ghostty", &last) && !here(None, "iTerm", &last));
        assert!(here(Some(true), "iTerm", &last) && !here(Some(false), "Ghostty", &last));
    }

    #[test]
    fn in_order_puts_the_listed_first_and_the_rest_as_found() {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let found = || v(&["Terminal", "iTerm", "Ghostty"]);
        assert_eq!(in_order(found(), &v(&["Ghostty"])), ["Ghostty", "Terminal", "iTerm"]);
        assert_eq!(in_order(found(), &v(&["Gone", "iTerm", "Terminal"])), ["iTerm", "Terminal", "Ghostty"]);
        assert_eq!(in_order(found(), &[]), found());
    }

    #[test]
    fn ghostty_needs_1_4() {
        for v in ["1.4.0", "1.4", "1.10.2", "2.0.0", "1.4.0-dev"] { assert!(ghostty_new_enough(v), "{v}"); }
        for v in ["1.3.1", "1.2.0", "0.9", "", "x.y"] { assert!(!ghostty_new_enough(v), "{v}"); }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ghostty_is_known_on_macos_only_by_its_mac_id() {
        assert!(known("Ghostty"));
        assert!(!known("ghostty"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_keeps_lowercase_ghostty() {
        assert!(known("ghostty"));
        assert!(!known("Ghostty"));
    }

    #[cfg(target_os = "macos")]
    #[ignore]
    #[test]
    fn this_mac_lists_ghostty() { assert!(launchers(&[]).contains(&"Ghostty".into())); }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_front_parses_proc_stat_and_picks_closest_hyprland_client() {
        assert_eq!(proc_ppid_and_tty("1234 (my (app) 2) S 567 1234 567 34818 1234"), Some((567, 34818)));
        assert_eq!(proc_ppid_and_tty("invalid"), None);
        let clients = br#"[
            {"address": "0xdeadbeef", "pid": 900},
            {"address": "0xbad;rm", "pid": 567},
            {"address": "0x1234abcd", "pid": 567}
        ]"#;
        assert_eq!(hyprland_client_address(clients, &[1234, 567, 900]), Some("0x1234abcd".into()));
        assert_eq!(hyprland_client_address(clients, &[900, 567]), Some("0xdeadbeef".into()));
        assert_eq!(hyprland_client_address(clients, &[9999]), None);
    }
}

#[cfg(all(test, windows))]
mod win_tests {
    use super::*;

    #[test]
    fn parse_win_hwnd_cases() {
        assert_eq!(parse_win_hwnd("hwnd:0x1a2b"), Some(0x1a2b));
        assert_eq!(parse_win_hwnd("hwnd:0XFF"), Some(0xff));
        assert_eq!(parse_win_hwnd("hwnd:0x0"), None);
        assert_eq!(parse_win_hwnd("hwnd:1234"), None);
        assert_eq!(parse_win_hwnd("/dev/ttys001"), None);
        assert_eq!(parse_win_hwnd(""), None);
    }

    #[test]
    fn win_front_invalid_tty_is_not_found() {
        assert_eq!(front("", None), Err(FrontRefused::NotFound));
        assert_eq!(front("not-an-hwnd", None), Err(FrontRefused::NotFound));
        assert_eq!(front("hwnd:0x1", None), Err(FrontRefused::NotFound));
    }

    #[test]
    fn win_launchers_always_includes_console() {
        let got = launchers(&[]);
        assert!(got.contains(&"控制台窗口".to_string()), "{got:?}");
        for app in &got {
            assert!(known(app), "unknown launcher {app}");
        }
    }
}
