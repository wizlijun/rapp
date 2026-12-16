#![cfg(unix)]
//! The shell hook in real shells: zsh, bash and fish started the way the holder starts them (`shell::install` +
//! `shell::launch`) in a pty of the test's own, with `HOME` a temporary directory holding known startup files. The
//! output is read back with the holder's own scanner. A shell that is not installed skips its tests with a note.

#[path = "common/pty.rs"]
mod pty;

use portable_pty::{native_pty_system, Child, CommandBuilder, PtySize};
use rapp_term::pty::ps::{Event, Scanner};
use rapp_term::pty::shell::{self, Report, Restore};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(15);
const MISSING: &str = "rApp：上次的环境";

/// The path of `name` when it is installed (a fixed path is taken as is), else a printed note and none.
fn shell_path(name: &str) -> Option<String> {
    let found = if name.starts_with('/') {
        Path::new(name).is_file().then(|| name.to_string())
    } else {
        ["/bin", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"]
            .iter()
            .map(|d| format!("{d}/{name}"))
            .find(|p| Path::new(p).is_file())
    };
    if found.is_none() {
        eprintln!("note: {name} is not installed here; its test is skipped");
    }
    found
}

/// One shell in a pty, its output collected.
struct Sh {
    child: Box<dyn Child + Send + Sync>,
    writer: Box<dyn Write + Send>,
    out: Arc<Mutex<Vec<u8>>>,
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

#[derive(Debug, Clone, PartialEq)]
enum Ev {
    R(Report),
    /// Whether the hook marked it as a new, empty line.
    Prompt(bool),
}

impl Sh {
    /// `command` started through the hook in `hook_root` (its `shell/` installed there), with `home` as `HOME`.
    fn start(command: &[&str], hook_root: &Path, home: &Path, zdotdir: Option<&str>, restore: Option<&Restore>) -> Sh {
        Sh::start_env(command, hook_root, home, zdotdir, restore, &[])
    }

    /// `start` with `extra` in the environment too, over what it sets.
    fn start_env(command: &[&str], hook_root: &Path, home: &Path, zdotdir: Option<&str>, restore: Option<&Restore>, extra: &[(&str, String)]) -> Sh {
        let hook = shell::install(hook_root).unwrap();
        let command: Vec<String> = command.iter().map(|s| s.to_string()).collect();
        let l = shell::launch(&command, &hook, zdotdir, restore).expect("a hooked shell");
        static OPEN: Mutex<()> = Mutex::new(());
        let pair = {
            let _one = OPEN.lock().unwrap_or_else(|e| e.into_inner());
            native_pty_system().openpty(PtySize { rows: 30, cols: 200, pixel_width: 0, pixel_height: 0 }).unwrap()
        };
        let mut cmd = CommandBuilder::new(&command[0]);
        cmd.args(&l.args);
        cmd.env_clear();
        cmd.env("HOME", home);
        cmd.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        cmd.env("TERM", "xterm-256color");
        cmd.env("LANG", "en_US.UTF-8");
        // As in Terminal.app: macOS's /etc/bashrc and /etc/zshrc then add prompt hooks of their own.
        cmd.env("TERM_PROGRAM", "Apple_Terminal");
        cmd.env("TERM_SESSION_ID", "w0t0p0:ABC");
        cmd.env("USER", std::env::var("USER").unwrap_or_else(|_| "u".into()));
        for (k, v) in &l.set {
            cmd.env(k, v);
        }
        for k in &l.unset {
            cmd.env_remove(k);
        }
        for (k, v) in extra {
            cmd.env(k, v);
        }
        cmd.cwd(home);
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = pair.master.take_writer().unwrap();
        let out = Arc::new(Mutex::new(Vec::new()));
        let sink = out.clone();
        std::thread::spawn(move || {
            let mut b = [0u8; 8192];
            loop {
                match reader.read(&mut b) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sink.lock().unwrap().extend_from_slice(&b[..n]),
                }
            }
        });
        Sh { child, writer, out, _master: pair.master }
    }

    fn output(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
    }

    fn events(&self) -> Vec<Ev> {
        let mut sc = Scanner::default();
        let mut got = Vec::new();
        sc.feed(&self.out.lock().unwrap(), |e| match e {
            Event::Shell(r) => got.push(Ev::R(r)),
            Event::Prompt { own } => got.push(Ev::Prompt(own)),
            _ => {}
        });
        got
    }

    /// Waits until `f` holds for the events so far.
    fn wait(&self, what: &str, f: impl Fn(&[Ev]) -> bool) -> Vec<Ev> {
        let end = Instant::now() + WAIT;
        loop {
            let ev = self.events();
            if f(&ev) {
                return ev;
            }
            assert!(Instant::now() < end, "never saw {what}: {ev:?}\noutput: {:?}", self.output());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The output without its OSC sequences: what the user sees. Counting in it is safe, where the raw output's
    /// `cwd=<base64>` could hold the very text counted (a home path that encodes to `…U1…`).
    fn visible(&self) -> String {
        strip_osc(&self.output())
    }

    /// Waits until the visible output shows `text`; that output.
    fn wait_output(&self, text: &str) -> String {
        let end = Instant::now() + WAIT;
        loop {
            let o = self.visible();
            if o.contains(text) {
                return o;
            }
            assert!(Instant::now() < end, "never saw {text:?}: {o:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn prompts(&self) -> usize {
        self.events().iter().filter(|e| matches!(e, Ev::Prompt(_))).count()
    }

    /// Waits for the `n`th prompt.
    fn wait_prompt(&self, n: usize) {
        self.wait(&format!("prompt {n}"), |ev| ev.iter().filter(|e| matches!(e, Ev::Prompt(_))).count() >= n);
    }

    /// Types `line` and a return at the next prompt, then waits for the prompt after it.
    fn run(&mut self, line: &str) {
        let n = self.prompts().max(1);
        self.wait_prompt(n);
        self.writer.write_all(line.as_bytes()).unwrap();
        self.writer.write_all(b"\r").unwrap();
        self.writer.flush().unwrap();
        self.wait_prompt(n + 1);
    }
}

impl Drop for Sh {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn states(ev: &[Ev]) -> Vec<(Option<String>, Option<String>)> {
    ev.iter()
        .filter_map(|e| match e {
            Ev::R(Report::State { cwd, venv, .. }) => Some((cwd.clone(), venv.clone())),
            _ => None,
        })
        .collect()
}

fn runs(ev: &[Ev]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match e {
            Ev::R(Report::Run(c)) => Some(c.clone()),
            _ => None,
        })
        .collect()
}

/// A home with these files in it.
/// `s` without its OSC sequences (`ESC ]` up to a BEL or `ESC \\`); an unfinished one is dropped to the end.
fn strip_osc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find("\x1b]") {
        out.push_str(&rest[..at]);
        let body = &rest[at + 2..];
        let end = [body.find('\x07').map(|i| i + 1), body.find("\x1b\\").map(|i| i + 2)].into_iter().flatten().min();
        rest = end.map_or("", |e| &body[e..]);
    }
    out.push_str(rest);
    out
}

#[test]
fn strip_osc_keeps_only_what_shows() {
    let raw = "a\x1b]7502;state;cwd=xU1x\x07b\x1b]7;file://h/U1\x1b\\c\x1b]133;A";
    assert_eq!(strip_osc(raw), "abc");
    assert_eq!(strip_osc("plain U1"), "plain U1");
}

fn home(files: &[(&str, &str)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for (name, body) in files {
        let p = d.path().join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    d
}

fn is_tmp(cwd: &Option<String>) -> bool {
    matches!(cwd.as_deref(), Some("/tmp" | "/private/tmp"))
}

#[test]
fn zsh_reports_cwd_and_venv() {
    let Some(zsh) = shell_path("zsh") else { return };
    let (h, root) = (home(&[(".zshrc", "PS1='%# '\n")]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
    let first = sh.wait("the first state", |ev| !states(ev).is_empty());
    let home_dir = h.path().canonicalize().unwrap();
    let (cwd, venv) = states(&first)[0].clone();
    assert_eq!(cwd.map(|c| Path::new(&c).canonicalize().unwrap()), Some(home_dir));
    assert_eq!(venv, None);
    sh.run("export VIRTUAL_ENV=/x/v; cd /tmp");
    let ev = sh.wait("the new state", |ev| states(ev).iter().any(|(c, v)| is_tmp(c) && v.as_deref() == Some("/x/v")));
    // Only changes are reported: a command that changes nothing brings a prompt and no state.
    let before = states(&ev).len();
    sh.run("true");
    assert_eq!(states(&sh.events()).len(), before, "{:?}", sh.events());
}

#[test]
fn zsh_reports_run_then_prompt() {
    let Some(zsh) = shell_path("zsh") else { return };
    let (h, root) = (home(&[(".zshrc", "PS1='%# '\n")]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
    sh.run("sleep 0.2");
    let ev = sh.events();
    let at = ev.iter().position(|e| *e == Ev::R(Report::Run("sleep 0.2".into()))).unwrap_or_else(|| panic!("{ev:?}"));
    assert!(ev[at..].contains(&Ev::Prompt(true)), "{ev:?}");
}

#[test]
fn zsh_nested_sees_user_zdotdir() {
    let Some(zsh) = shell_path("zsh") else { return };
    let line = r#"echo "[${ZDOTDIR-unset}][${RAPP_ZDOTDIR-unset}]""#;
    let (h, root) = (home(&[(".zshrc", "PS1='%# '\nMARK=home\n"), ("z/.zshrc", "PS1='%# '\nMARK=z\n")]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
    sh.run(line);
    sh.wait_output("[unset][unset]");
    sh.run("echo M=$MARK");
    sh.wait_output("M=home");

    let z = h.path().join("z");
    let z = z.to_str().unwrap();
    let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), Some(z), None);
    sh.run(line);
    sh.wait_output(&format!("[{z}][unset]"));
    // The user's own ZDOTDIR is where zsh read the .zshrc from.
    sh.run("echo M=$MARK");
    sh.wait_output("M=z");
    // A zsh started inside sees no trace of the hook.
    sh.run(r#"zsh -c 'echo "N[${RAPP_ZDOTDIR-unset}][$+functions[_rapp_precmd]]"'"#);
    sh.wait_output("N[unset][0]");
}

#[test]
fn zsh_keeps_user_precmd_and_status() {
    let Some(zsh) = shell_path("zsh") else { return };
    // A precmd function, a hook added the oh-my-zsh way, and the status in the prompt itself.
    let rc = "PS1='S%?%# '\nprecmd() { print -n \"U$?\" }\nautoload -Uz add-zsh-hook\n_u() { print -n \"H$?\" }\nadd-zsh-hook precmd _u\n";
    let (h, root) = (home(&[(".zshrc", rc)]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
    sh.run("false");
    sh.wait_output("U1");
    sh.wait_output("H1");
    sh.wait_output("S1");
    sh.run("false");
    // Counted in what shows (a cwd's base64 may hold "U1"), once both hooks of the second prompt printed: ours may
    // mark the prompt before theirs runs.
    let counts = |o: &str| (o.matches("U1").count(), o.matches("H1").count());
    let end = Instant::now() + WAIT;
    while counts(&sh.visible()) < (2, 2) {
        assert!(Instant::now() < end, "{:?}", sh.output());
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200));
    let out = sh.visible();
    assert_eq!(counts(&out), (2, 2), "{out:?}");
    // Ours is still there beside theirs, on later prompts too.
    sh.run("cd /");
    let ev = sh.wait("state for /", |ev| states(ev).iter().any(|(c, _)| c.as_deref() == Some("/")));
    assert!(ev.iter().filter(|e| matches!(e, Ev::Prompt(_))).count() >= 3, "{ev:?}");
    assert!(runs(&ev).contains(&"false".to_string()), "{ev:?}");
}

/// Nothing in our hook fails as the user's own traps see it.
#[test]
fn zsh_hook_sets_off_no_error_trap() {
    let Some(zsh) = shell_path("zsh") else { return };
    for rc in ["TRAPZERR() { echo ZE-$((1+1)) }", "trap 'echo ZE-$((1+1))' ZERR"] {
        let (h, root) = (home(&[(".zshrc", &format!("PS1='$ '\n{rc}\n"))]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
        sh.run("cd /");
        sh.run("echo one");
        assert!(!sh.visible().contains("ZE-2"), "{rc}: {:?}", sh.output());
        sh.run("false");
        sh.wait_output("ZE-2");
    }
}

fn bash_shells() -> Vec<String> {
    ["/bin/bash", "/opt/homebrew/bin/bash", "/usr/local/bin/bash"].into_iter().filter_map(shell_path).collect()
}

#[test]
fn bash_reports_whole_line() {
    for bash in bash_shells() {
        let (h, root) = (home(&[(".bash_profile", "PS1='$ '\n")]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&bash, "-l"], root.path(), h.path(), None, None);
        sh.run("echo a | cat");
        sh.run("cd /tmp");
        // An empty line runs nothing: no run report for it.
        sh.run("");
        let ev = sh.wait("state for /tmp", |ev| states(ev).iter().any(|(c, _)| is_tmp(c)));
        assert_eq!(runs(&ev), ["echo a | cat", "cd /tmp"], "{bash}: {ev:?}");
        assert!(!ev.contains(&Ev::Prompt(false)), "{bash}: {ev:?}");
        let at = ev.iter().position(|e| *e == Ev::R(Report::Run("echo a | cat".into()))).unwrap();
        assert!(ev[at..].contains(&Ev::Prompt(true)), "{bash}: {ev:?}");
    }
}

#[test]
fn bash_never_reports_a_line_kept_out_of_history() {
    for bash in bash_shells() {
        // A leading space (or a HISTIGNORE pattern) keeps the line out of the history, so it is a secret: no run
        // report at all.
        let cases = [
            ("HISTCONTROL=ignorespace", " echo secret"),
            ("HISTCONTROL=ignoreboth", " echo secret"),
            ("HISTCONTROL=erasedups:ignorespace", " echo secret"),
            ("HISTIGNORE='*secret*'", "echo secret"),
        ];
        for (ctl, secret) in cases {
            let rc = format!("PS1='$ '\n{ctl}\n");
            let (h, root) = (home(&[(".bash_profile", rc.as_str())]), tempfile::tempdir().unwrap());
            let mut sh = Sh::start(&[&bash, "-l"], root.path(), h.path(), None, None);
            sh.run("echo a | cat");
            sh.run(secret);
            sh.run("echo ok");
            let ev = sh.events();
            assert_eq!(runs(&ev), ["echo a | cat", "echo ok"], "{bash} {ctl}: {ev:?}");
        }
    }
}

#[test]
fn zsh_never_reports_a_line_kept_out_of_history() {
    let Some(zsh) = shell_path("zsh") else { return };
    let (h, root) = (home(&[(".zshrc", "PS1='%# '\nsetopt HIST_IGNORE_SPACE\n")]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
    sh.run(" echo secret");
    sh.run("echo ok");
    let ev = sh.events();
    assert_eq!(runs(&ev), ["echo ok"], "{ev:?}");
    // Without the option the line goes into the history, and so into the report.
    let (h, root) = (home(&[(".zshrc", "PS1='%# '\n")]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
    sh.run(" echo spaced");
    let ev = sh.events();
    assert_eq!(runs(&ev), [" echo spaced"], "{ev:?}");
}

#[test]
fn fish_never_reports_a_line_starting_with_a_space() {
    let Some(fish) = shell_path("fish") else { return };
    let (h, root) = (home(&[(".config/fish/config.fish", "function fish_prompt; echo -n '> '; end\n")]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&fish, "-l"], root.path(), h.path(), None, None);
    sh.run(" echo secret");
    sh.run("echo ok");
    let ev = sh.events();
    assert_eq!(runs(&ev), ["echo ok"], "{ev:?}");
    // fish's own prompt can carry a mark too: the hook's are there as well, one for each new line.
    assert!(ev.iter().filter(|e| **e == Ev::Prompt(true)).count() >= 3, "{ev:?}");
}

#[test]
fn bash_existing_debug_trap_left_alone() {
    for bash in bash_shells() {
        let (h, root) = (home(&[(".bash_profile", "PS1='$ '\ntrap 'X=1' DEBUG\n")]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&bash, "-l"], root.path(), h.path(), None, None);
        sh.run("trap -p DEBUG");
        sh.wait_output("trap -- 'X=1' DEBUG");
        sh.run("cd /tmp");
        let ev = sh.wait("state for /tmp", |ev| states(ev).iter().any(|(c, _)| is_tmp(c)));
        assert!(runs(&ev).is_empty(), "{bash}: {ev:?}");
        // Each state report says no runs come, so the holder looks at the program in front instead.
        let norun: Vec<bool> = ev.iter().filter_map(|e| match e { Ev::R(Report::State { norun, .. }) => Some(*norun), _ => None }).collect();
        assert!(!norun.is_empty() && norun.iter().all(|n| *n), "{bash}: {ev:?}");
    }
}

#[test]
fn bash_hooked_says_nothing_of_norun() {
    for bash in bash_shells() {
        let (h, root) = (home(&[(".bash_profile", "PS1='$ '\n")]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&bash, "-l"], root.path(), h.path(), None, None);
        sh.run("cd /tmp");
        let ev = sh.wait("state for /tmp", |ev| states(ev).iter().any(|(c, _)| is_tmp(c)));
        assert!(!ev.iter().any(|e| matches!(e, Ev::R(Report::State { norun: true, .. }))), "{bash}: {ev:?}");
        assert!(!sh.output().contains("norun="), "{bash}");
    }
}

#[test]
fn bash_reads_login_files() {
    for bash in bash_shells() {
        let (h, root) = (home(&[(".bash_profile", "PS1='$ '\nexport MARK=1\n"), (".bashrc", "RC=1\n")]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&bash, "-l"], root.path(), h.path(), None, None);
        sh.run("echo M$MARK R$RC L${RAPP_BASH_LOGIN-gone}");
        // A login shell reads .bash_profile only, as bash itself does.
        sh.wait_output("M1 R Lgone");
    }
}

#[test]
fn bash_without_login_reads_bashrc() {
    for bash in bash_shells() {
        let (h, root) = (home(&[(".bash_profile", "export MARK=1\n"), (".bashrc", "PS1='$ '\nRC=1\n")]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&bash], root.path(), h.path(), None, None);
        sh.run("echo M$MARK R$RC");
        sh.wait_output("M R1");
    }
}

#[test]
fn bash_keeps_user_prompt_command_and_status() {
    for bash in bash_shells() {
        let rc = "PS1='$ '\nPROMPT_COMMAND='printf \"U$?\"'\n";
        let (h, root) = (home(&[(".bash_profile", rc)]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&bash, "-l"], root.path(), h.path(), None, None);
        sh.run("false");
        sh.wait_output("U1");
        let ev = sh.events();
        assert_eq!(runs(&ev), ["false"], "{bash}: {ev:?}");
    }
}

#[test]
fn fish_reports_state_and_run() {
    let Some(fish) = shell_path("fish") else { return };
    let (h, root) = (home(&[(".config/fish/config.fish", "function fish_prompt; echo -n '> '; end\n")]), tempfile::tempdir().unwrap());
    let mut sh = Sh::start(&[&fish, "-l"], root.path(), h.path(), None, None);
    sh.run("set -gx VIRTUAL_ENV /x/v; cd /tmp");
    let ev = sh.wait("the new state", |ev| states(ev).iter().any(|(c, v)| is_tmp(c) && v.as_deref() == Some("/x/v")));
    assert!(runs(&ev).contains(&"set -gx VIRTUAL_ENV /x/v; cd /tmp".to_string()), "{ev:?}");
}

/// The hooked shells installed here, each with the startup file that sets a plain prompt.
fn all_shells() -> Vec<(String, &'static str, &'static str)> {
    let mut v = Vec::new();
    if let Some(z) = shell_path("zsh") {
        v.push((z, ".zshrc", "PS1='%# '\n"));
    }
    for b in bash_shells() {
        v.push((b, ".bash_profile", "PS1='$ '\n"));
    }
    if let Some(f) = shell_path("fish") {
        v.push((f, ".config/fish/config.fish", "function fish_prompt; echo -n '> '; end\n"));
    }
    v
}

#[test]
fn restore_missing_venv_prints_once() {
    for (shell, rc, body) in all_shells() {
        let (h, root) = (home(&[(rc, body)]), tempfile::tempdir().unwrap());
        let r = Restore { venv: Some("/nope".into()), conda: Some("/nope2".into()) };
        let mut sh = Sh::start(&[&shell, "-l"], root.path(), h.path(), None, Some(&r));
        let gone = if shell.ends_with("fish") { "echo V(set -q RAPP_RESTORE_VENV; or echo gone)" } else { "echo V${RAPP_RESTORE_VENV-gone}" };
        sh.run(gone);
        let out = sh.wait_output("Vgone");
        let venv = "rApp：上次的环境 /nope 已不在，没有激活";
        let conda = "rApp：上次的环境 /nope2 已不在，没有激活";
        assert_eq!(out.matches(venv).count(), 1, "{shell}: {out:?}");
        assert_eq!(out.matches(conda).count(), 1, "{shell}: {out:?}");
        // Conda first, the venv second.
        assert!(out.find(conda) < out.find(venv), "{shell}: {out:?}");
        assert_eq!(out.matches(MISSING).count(), 2, "{shell}: {out:?}");
    }
}

#[test]
fn restore_activates_venv() {
    for (shell, rc, body) in all_shells() {
        let (h, root) = (home(&[(rc, body)]), tempfile::tempdir().unwrap());
        let v: PathBuf = h.path().join("v");
        let vs = v.to_str().unwrap().to_string();
        std::fs::create_dir_all(v.join("bin")).unwrap();
        std::fs::write(v.join("bin/activate"), format!("export VIRTUAL_ENV='{vs}'\n")).unwrap();
        std::fs::write(v.join("bin/activate.fish"), format!("set -gx VIRTUAL_ENV '{vs}'\n")).unwrap();
        let r = Restore { venv: Some(vs.clone()), conda: None };
        let sh = Sh::start(&[&shell, "-l"], root.path(), h.path(), None, Some(&r));
        let ev = sh.wait("the first state", |ev| !states(ev).is_empty());
        assert_eq!(states(&ev)[0].1.as_deref(), Some(vs.as_str()), "{shell}: {ev:?}");
        assert!(!sh.output().contains(MISSING), "{shell}: {:?}", sh.output());
    }
}

// The holder itself: `rapp-term run` starts the shell through the hook unless term.json turns it off.

fn holder_env(h: &Path) -> Vec<(&'static str, String)> {
    vec![("HOME", h.display().to_string()), ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()), ("TERM", "xterm-256color".into())]
}

/// Taken out of the holder's environment, so a ZDOTDIR or hook variable set where the tests run changes nothing.
const SEALED: [&str; 5] = ["ZDOTDIR", "RAPP_ZDOTDIR", "RAPP_BASH_LOGIN", "RAPP_RESTORE_VENV", "RAPP_RESTORE_CONDA"];

#[test]
fn the_holder_starts_zsh_through_the_hook() {
    let Some(zsh) = shell_path("zsh") else { return };
    let d = pty::short_dir();
    let term = d.path().join("t");
    let h = home(&[(".zshrc", "PS1='%# '\n")]);
    let env = holder_env(h.path());
    let mut w = pty::Window::start_env(&term, &["--", &zsh, "-l"], &env, &SEALED);
    w.wait_output("\x1b]7502;state;cwd=");
    w.type_in(b"echo \"[${ZDOTDIR-unset}]\"\r");
    w.wait_output("[unset]");
    let shell_dir = term.join("shell");
    assert!(shell_dir.join("zsh/.zshenv").is_file() && term.join("saved").is_dir());
}

#[test]
fn shell_hook_off_starts_the_shell_plain() {
    let Some(zsh) = shell_path("zsh") else { return };
    let d = pty::short_dir();
    let term = d.path().join("t");
    std::fs::write(d.path().join("term.json"), r#"{"shellHook":false}"#).unwrap();
    let h = home(&[(".zshrc", "PS1='%# '\n")]);
    let env = holder_env(h.path());
    let mut w = pty::Window::start_env(&term, &["--", &zsh, "-l"], &env, &SEALED);
    w.type_in(b"echo D$((1+1))\r");
    w.wait_output("D2");
    assert!(!w.output().contains("\x1b]7502;"), "{:?}", w.output());
}

/// Every way zsh has to start a new line with text in it: the hook does not mark such a line as an empty one.
#[test]
fn zsh_marks_no_line_it_fills_itself() {
    let Some(zsh) = shell_path("zsh") else { return };
    let rc = "PS1='$ '\nbindkey -e\nsetopt HIST_VERIFY\nput() { print -z 'echo Z' }\n\
              bindkey '^X^O' accept-line-and-down-history '^X^N' accept-and-infer-next-history '^X^P' push-input '^X^E' push-line-or-edit\n";
    // The keys, after "echo one" and "echo two" were run, and what is then in the new line.
    for (what, keys, filled) in [
        ("print -z", "put\r", "echo Z"),
        ("push-line", "echo P\x1bqtrue\r", "echo P"),
        ("accept-and-hold", "echo H\x1ba", "echo H"),
        ("accept-line-and-down-history", "\x1b[A\x1b[A\x18\x0f", "echo two"),
        ("accept-and-infer-next-history", "echo one\x18\x0e", "echo two"),
        ("HIST_VERIFY", "!!\r", "echo two"),
        ("push-line-or-edit", "echo 'a\rb'\x18\x05", "echo 'a"),
        // An empty line first, what was pushed in the one after it.
        ("push-input", "echo 'a\rb'\x18\x10", ""),
    ] {
        let (h, root) = (home(&[(".zshrc", rc)]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&zsh, "-l"], root.path(), h.path(), None, None);
        sh.run("echo one");
        sh.run("echo two");
        assert_eq!(next_line(&mut sh, keys), (filled.is_empty(), filled.to_string()), "{what}: {:?}", sh.output());
        if filled.is_empty() {
            assert_eq!(next_line(&mut sh, "true\r"), (false, "echo 'a".to_string()), "{what}: {:?}", sh.output());
        }
    }
}

/// Types `keys` once zsh's line editor runs (until then they are the terminal driver's). Of the next prompt: whether
/// the hook marked its line as an empty one, and what is in it (its first line).
fn next_line(sh: &mut Sh, keys: &str) -> (bool, String) {
    let wait = |sh: &Sh, n: usize| {
        let end = Instant::now() + WAIT;
        while sh.prompts() < n || !sh.output().ends_with("\x1b[?2004h") {
            assert!(Instant::now() < end, "no prompt {n} after {keys:?}: {:?}", sh.output());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let n = sh.prompts();
    wait(sh, n);
    sh.writer.write_all(keys.as_bytes()).unwrap();
    sh.writer.flush().unwrap();
    wait(sh, n + 1);
    let own = sh.events().into_iter().rfind(|e| matches!(e, Ev::Prompt(_))) == Some(Ev::Prompt(true));
    let out = sh.output();
    let (_, line) = out.rsplit_once("$ ").unwrap();
    (own, line.split('\x1b').next().unwrap().to_string())
}

/// bash draws a line it expanded for checking (histverify) or could not expand (histreedit) again, with no new mark.
#[test]
fn bash_marks_no_line_it_puts_back() {
    for bash in bash_shells() {
        let (h, root) = (home(&[(".bash_profile", "PS1='$ '\nHISTFILE=\nshopt -s histverify histreedit\n")]), tempfile::tempdir().unwrap());
        let mut sh = Sh::start(&[&bash, "-l"], root.path(), h.path(), None, None);
        sh.run("echo one");
        for (keys, filled) in [("!!\r", "$ echo one"), ("\x15!nosuch\r", "$ !nosuch")] {
            let n = sh.prompts();
            let end = Instant::now() + WAIT;
            let seen = sh.output().len();
            sh.writer.write_all(keys.as_bytes()).unwrap();
            sh.writer.flush().unwrap();
            while !sh.output()[seen..].contains(filled) {
                assert!(Instant::now() < end, "{bash}: {:?}", sh.output());
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(sh.prompts(), n, "{bash}: {:?}", sh.output());
        }
    }
}


// ---- the AI CLIs' default model (model tier spec §3) ----

/// A directory with fake `claude`, `codex` and `agy` that print their name and arguments, and the environment that
/// puts them first on the PATH beside what the holder gives the shell (`stop`: codex cannot use its default).
fn fake_clis(stop: bool) -> (tempfile::TempDir, Vec<(&'static str, String)>) {
    use std::os::unix::fs::PermissionsExt as _;
    let d = tempfile::tempdir().unwrap();
    for c in ["claude", "codex", "agy"] {
        let p = d.path().join(c);
        std::fs::write(&p, format!("#!/bin/sh\nprintf 'ARGV({c}):'; printf '%s|' \"$@\"; printf '\\n'\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let cache = tempfile::tempdir().unwrap();
    if stop {
        // Fetched just now: one older than a week is not believed.
        let now = std::process::Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output().unwrap().stdout;
        let now = String::from_utf8(now).unwrap();
        let cache_text = format!(r#"{{"fetched_at":"{}","models":[{{"slug":"gpt-6-luna","visibility":"list"}}]}}"#, now.trim());
        std::fs::write(cache.path().join("models_cache.json"), cache_text).unwrap();
    }
    let mut env: Vec<(&'static str, String)> = rapp_term::ai_start::env(Some(cache.path()))
        .into_iter()
        .map(|(k, v)| (&*Box::leak(k.into_boxed_str()), v))
        .collect();
    env.push(("PATH", format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", d.path().display())));
    (d, env)
}

const SAY_CLAUDE: &str = "rApp：这次用 Opus 5.5 · H（默认）";

/// Runs each line in `shell` started through the hook with the fake CLIs; what shows.
fn ai_lines(shell: &[&str], rc: &[(&str, &str)], stop: bool, lines: &[&str]) -> String {
    let (h, root) = (home(rc), tempfile::tempdir().unwrap());
    let (_bin, env) = fake_clis(stop);
    let mut sh = Sh::start_env(shell, root.path(), h.path(), None, None, &env);
    for l in lines {
        sh.run(l);
    }
    sh.visible()
}

/// The checks every shell passes: defaults with no model, none with one, subcommands and --version as they are.
fn ai_defaults_in(shell: &[&str], rc: &[(&str, &str)]) {
    let o = ai_lines(
        shell,
        rc,
        false,
        &["claude", "claude --model x hi", "claude mcp list", "claude --version", "codex -c model=y", "codex resume --last", "agy models", "agy"],
    );
    assert!(o.contains("ARGV(claude):--model|claude-opus-5-5|--effort|high|\r\n"), "{o}");
    assert_eq!(o.matches(SAY_CLAUDE).count(), 1, "{o}");
    assert!(o.contains("ARGV(claude):--model|x|hi|"), "{o}");
    assert!(o.contains("ARGV(claude):mcp|list|"), "{o}");
    assert!(o.contains("ARGV(claude):--version|"), "{o}");
    assert!(o.contains("ARGV(codex):-c|model=y|"), "{o}");
    assert!(o.contains("rApp：这次用 GPT-6.2 Sol · H（默认）"), "{o}");
    assert!(o.contains("ARGV(codex):-m|gpt-6.2-sol|-c|model_reasoning_effort=high|resume|--last|"), "{o}");
    assert!(o.contains("ARGV(agy):models|"), "{o}");
    assert!(o.contains("ARGV(agy):--model|gemini-4-neon-high|"), "{o}");
}

/// codex that cannot use its default is not started: the line says why, and the command fails.
fn ai_stop_in(shell: &[&str], rc: &[(&str, &str)]) {
    let o = ai_lines(shell, rc, true, &["codex; echo rc=$?", "codex -m gpt-6-luna"]);
    assert!(o.contains("rApp：这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-6-luna"), "{o}");
    assert!(o.contains("rc=1"), "{o}");
    assert_eq!(o.matches("ARGV(codex):").count(), 1, "{o}");
    assert!(o.contains("ARGV(codex):-m|gpt-6-luna|"), "{o}");
    // It tells the holder that the terminal waits for the person, once; the next command runs after that.
    let ev = sh_events_of(shell, rc);
    let why = "这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-6-luna";
    let at = ev.iter().position(|e| *e == Ev::R(Report::Need(why.into()))).unwrap_or_else(|| panic!("{ev:?}"));
    assert_eq!(ev.iter().filter(|e| matches!(e, Ev::R(Report::Need(_)))).count(), 1, "{ev:?}");
    assert!(ev[at..].contains(&Ev::R(Report::Run("codex -m gpt-6-luna".into()))), "{ev:?}");
}

/// The hook's reports when `codex` is stopped, then run with a model.
fn sh_events_of(shell: &[&str], rc: &[(&str, &str)]) -> Vec<Ev> {
    let (h, root) = (home(rc), tempfile::tempdir().unwrap());
    let (_bin, env) = fake_clis(true);
    let mut sh = Sh::start_env(shell, root.path(), h.path(), None, None, &env);
    sh.run("codex");
    sh.run("codex -m gpt-6-luna");
    sh.events()
}

#[test]
fn zsh_ai_clis_get_the_default() {
    let Some(zsh) = shell_path("zsh") else { return };
    ai_defaults_in(&[&zsh, "-l"], &[(".zshrc", "PS1='%# '\n")]);
}

#[test]
fn bash_ai_clis_get_the_default() {
    let Some(bash) = shell_path("bash") else { return };
    ai_defaults_in(&[&bash, "-l"], &[(".bash_profile", "PS1='$ '\n")]);
}

#[test]
fn fish_ai_clis_get_the_default() {
    let Some(fish) = shell_path("fish") else { return };
    ai_defaults_in(&[&fish], &[]);
}

#[test]
fn zsh_codex_without_its_default_is_not_started() {
    let Some(zsh) = shell_path("zsh") else { return };
    ai_stop_in(&[&zsh, "-l"], &[(".zshrc", "PS1='%# '\n")]);
}

#[test]
fn bash_codex_without_its_default_is_not_started() {
    let Some(bash) = shell_path("bash") else { return };
    ai_stop_in(&[&bash, "-l"], &[(".bash_profile", "PS1='$ '\n")]);
}

#[test]
fn fish_codex_without_its_default_is_not_started() {
    let Some(fish) = shell_path("fish") else { return };
    ai_stop_in(&[&fish], &[]);
}

/// A provider or model the person picks in the environment counts when the CLI is called, also when it was set after the
/// shell started: the command runs as it is.
fn ai_env_in(shell: &[&str], rc: &[(&str, &str)], set: fn(&str, &str) -> String, unset: fn(&str) -> String) {
    let lines = [
        "claude".to_string(),
        set("ANTHROPIC_MODEL", "sonnet"),
        "claude".into(),
        unset("ANTHROPIC_MODEL"),
        set("CLAUDE_CODE_USE_BEDROCK", "0"),
        "claude".into(),
        set("CLAUDE_CODE_USE_BEDROCK", "True"),
        "claude".into(),
        unset("CLAUDE_CODE_USE_BEDROCK"),
        set("ANTHROPIC_BASE_URL", "http://gw"),
        "claude".into(),
        "codex".into(),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let o = ai_lines(shell, rc, false, &lines);
    assert_eq!(o.matches("ARGV(claude):--model|claude-opus-5-5|--effort|high|\r\n").count(), 2, "{o}");
    assert_eq!(o.matches("ARGV(claude):|\r\n").count(), 3, "{o}");
    assert_eq!(o.matches(SAY_CLAUDE).count(), 2, "{o}");
    // Claude's are claude's alone.
    assert!(o.contains("ARGV(codex):-m|gpt-6.2-sol|"), "{o}");
}

fn sh_set(k: &str, v: &str) -> String {
    format!("export {k}={v}")
}

fn sh_unset(k: &str) -> String {
    format!("unset {k}")
}

#[test]
fn zsh_ai_env_is_the_persons_choice() {
    let Some(zsh) = shell_path("zsh") else { return };
    ai_env_in(&[&zsh, "-l"], &[(".zshrc", "PS1='%# '\n")], sh_set, sh_unset);
}

#[test]
fn bash_ai_env_is_the_persons_choice() {
    let Some(bash) = shell_path("bash") else { return };
    ai_env_in(&[&bash, "-l"], &[(".bash_profile", "PS1='$ '\n")], sh_set, sh_unset);
}

#[test]
fn fish_ai_env_is_the_persons_choice() {
    let Some(fish) = shell_path("fish") else { return };
    ai_env_in(&[&fish], &[], |k, v| format!("set -gx {k} {v}"), |k| format!("set -e {k}"));
}

/// The default's words go in as they are: a model id with `*` or `[ ]` is never matched against file names.
fn ai_no_glob_in(shell: &[&str], rc: &[(&str, &str)]) {
    let (h, root, files) = (home(rc), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for f in ["xa", "xb", "a", "b"] {
        std::fs::write(files.path().join(f), "").unwrap();
    }
    let (_bin, mut env) = fake_clis(false);
    env.retain(|(k, _)| *k != "RAPP_AI_CLAUDE");
    env.push(("RAPP_AI_CLAUDE", "--model x* --effort [ab]".into()));
    let mut sh = Sh::start_env(shell, root.path(), h.path(), None, None, &env);
    sh.run(&format!("cd {} && claude", files.path().display()));
    let o = sh.visible();
    assert!(o.contains("ARGV(claude):--model|x*|--effort|[ab]|\r\n"), "{o}");
}

#[test]
fn zsh_defaults_are_never_globbed() {
    let Some(zsh) = shell_path("zsh") else { return };
    ai_no_glob_in(&[&zsh, "-l"], &[(".zshrc", "PS1='%# '\nsetopt globsubst\n")]);
}

#[test]
fn bash_defaults_are_never_globbed() {
    let Some(bash) = shell_path("bash") else { return };
    ai_no_glob_in(&[&bash, "-l"], &[(".bash_profile", "PS1='$ '\n")]);
}

#[test]
fn fish_defaults_are_never_globbed() {
    let Some(fish) = shell_path("fish") else { return };
    ai_no_glob_in(&[&fish], &[]);
}

/// A function of the user's own called `claude` stays theirs; an alias that calls `claude` goes through ours.
#[test]
fn a_users_own_function_stays() {
    if let Some(zsh) = shell_path("zsh") {
        let o = ai_lines(&[&zsh, "-l"], &[(".zshrc", "PS1='%# '\nclaude() { echo MINE-\"$@\" }\nalias codex='codex --foo'\n")], false, &["claude x", "codex"]);
        assert!(o.contains("MINE-x") && !o.contains(SAY_CLAUDE), "{o}");
        assert!(o.contains("ARGV(codex):-m|gpt-6.2-sol|-c|model_reasoning_effort=high|--foo|"), "{o}");
    }
    if let Some(bash) = shell_path("bash") {
        let o = ai_lines(&[&bash], &[(".bashrc", "PS1='$ '\nclaude() { echo MINE-\"$@\"; }\nalias codex='codex --foo'\n")], false, &["claude x", "codex"]);
        assert!(o.contains("MINE-x") && !o.contains(SAY_CLAUDE), "{o}");
        assert!(o.contains("ARGV(codex):-m|gpt-6.2-sol|-c|model_reasoning_effort=high|--foo|"), "{o}");
    }
}

/// Without the holder's defaults (an older holder, or a shell from outside) nothing changes.
#[test]
fn without_the_defaults_nothing_changes() {
    let Some(zsh) = shell_path("zsh") else { return };
    let (h, root) = (home(&[(".zshrc", "PS1='%# '\n")]), tempfile::tempdir().unwrap());
    let (bin, _) = fake_clis(false);
    let path = format!("{}:/usr/bin:/bin", bin.path().display());
    let mut sh = Sh::start_env(&[&zsh, "-l"], root.path(), h.path(), None, None, &[("PATH", path)]);
    sh.run("claude; whence -w claude");
    let o = sh.visible();
    assert!(o.contains("ARGV(claude):|\r\n") && o.contains("claude: command") && !o.contains("rApp："), "{o}");
}

// ---- an AI CLI that is not signed in (SF-261217-01) ----

/// Fakes whose status command answers as `how` says ("in", "out", "hang", "old": a CLI without the command), the hook
/// asking this build's rapp-term; what shows for each line, and the hook's reports. No real CLI or sign-in is touched.
fn login_lines(shell: &[&str], rc: &[(&str, &str)], how: &str, crew: bool, lines: &[&str]) -> (String, Vec<Ev>) {
    use std::os::unix::fs::PermissionsExt as _;
    let (h, root) = (home(rc), tempfile::tempdir().unwrap());
    let (bin, mut env) = fake_clis(false);
    for (c, ask, out) in [
        ("claude", "auth status", r#"{ "loggedIn": false }"#),
        ("codex", "login status", "Not logged in"),
        ("agy", "login --status", "Error: not signed in; run 'agy login' to sign in"),
    ] {
        let answer = match how {
            "in" => "exit 0".to_string(),
            "out" => format!("echo '{out}' >&2; exit 1"),
            "hang" => "sleep 60; exit 0".into(),
            _ => "echo 'unknown command' >&2; exit 1".into(),
        };
        let text = format!("#!/bin/sh\nif [ \"$*\" = '{ask}' ]; then {answer}; fi\nprintf 'ARGV({c}):'; printf '%s|' \"$@\"; printf '\\n'\n");
        std::fs::write(bin.path().join(c), text).unwrap();
        std::fs::set_permissions(bin.path().join(c), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    env.push(("RAPP_AI_CHECK", env!("CARGO_BIN_EXE_rapp-term").into()));
    if crew {
        env.push(("RAPP_AI_CREW", "1".into()));
    }
    let mut sh = Sh::start_env(shell, root.path(), h.path(), None, None, &env);
    for l in lines {
        sh.run(l);
    }
    (sh.visible(), sh.events())
}

fn login_in(shell: &[&str], rc: &[(&str, &str)]) {
    let three = ["claude", "codex", "agy hi"];
    // Not signed in: as typed, and one line that says so.
    let (o, _) = login_lines(shell, rc, "out", false, &three);
    for (want, say) in [
        ("ARGV(claude):|", "rApp：claude 还没登录，先登录；登录后下次再用 Opus 5.5 · H"),
        ("ARGV(codex):|", "rApp：codex 还没登录，先登录；登录后下次再用 GPT-6.2 Sol · H"),
        ("ARGV(agy):hi|", "rApp：agy 还没登录，先登录；登录后下次再用 Gemini 4 Neon · H"),
    ] {
        assert!(o.contains(want) && o.contains(say), "{want} {say}: {o}");
    }
    assert!(!o.contains("（默认）"), "{o}");
    // Signed in: the default, as before.
    let (o, _) = login_lines(shell, rc, "in", false, &three);
    assert!(o.contains("ARGV(claude):--model|claude-opus-5-5|--effort|high|"), "{o}");
    assert!(o.contains("ARGV(codex):-m|gpt-6.2-sol|") && o.contains("ARGV(agy):--model|gemini-4-neon-high|hi|"), "{o}");
    assert!(!o.contains("登录"), "{o}");
    // It cannot be told: a status command that hangs is given up, one that is not known is not taken for a no.
    for how in ["hang", "old"] {
        let t = std::time::Instant::now();
        let (o, _) = login_lines(shell, rc, how, false, &["agy"]);
        assert!(o.contains("ARGV(agy):|") && o.contains("rApp：没查出 agy 登录了没有，这次照原样启动，没有指定模型"), "{how}: {o}");
        assert!(t.elapsed() < std::time::Duration::from_secs(15), "{how}: {:?}", t.elapsed());
    }
    // Opened by another terminal: not started, also with a model named, and the terminal waits for the person.
    let (o, ev) = login_lines(shell, rc, "out", true, &["agy --model x hi", "claude; echo rc=$?", "agy models"]);
    let why = "agy 还没登录，没有启动。先在这台电脑上运行 agy login，登录好了再开";
    assert!(o.contains(why) && o.contains("先在这台电脑上运行 claude auth login") && o.contains("rc=1"), "{o}");
    assert!(!o.contains("ARGV(claude)") && !o.contains("ARGV(agy):--model"), "{o}");
    assert!(o.contains("ARGV(agy):models|"), "{o}");
    assert!(ev.contains(&Ev::R(Report::Need(why.into()))), "{ev:?}");
    let (o, _) = login_lines(shell, rc, "in", true, &["agy --model x hi"]);
    assert!(o.contains("ARGV(agy):--model|x|hi|"), "{o}");
}

#[test]
fn zsh_ai_cli_not_signed_in() {
    let Some(zsh) = shell_path("zsh") else { return };
    login_in(&[&zsh, "-l"], &[(".zshrc", "PS1='%# '\n")]);
}

#[test]
fn bash_ai_cli_not_signed_in() {
    let Some(bash) = shell_path("bash") else { return };
    login_in(&[&bash, "-l"], &[(".bash_profile", "PS1='$ '\n")]);
}

#[test]
fn fish_ai_cli_not_signed_in() {
    let Some(fish) = shell_path("fish") else { return };
    login_in(&[&fish], &[]);
}
