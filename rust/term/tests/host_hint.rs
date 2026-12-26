//! Reliability step 1 §10 (items 35–39): the shell hook gives AI tools started for a session the line about this device's
//! Host, the way the table says each takes it, and only then. Runs zsh and bash on the hook files themselves, with fake tools
//! that print their arguments; no terminal window is needed. fish is checked where it is installed.
#![cfg(unix)]

use rapp_term::ai_start::{self, HOST_HINT};
use std::path::Path;
use std::process::Command;

const ZSH: &str = include_str!("../src/pty/hook/rapp.zsh");
const BASH: &str = include_str!("../src/pty/hook/rapp.bash");
const FISH: &str = include_str!("../src/pty/hook/rapp.fish");

/// A directory of fake tools that print their name and each argument in brackets.
fn tools(d: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    for t in ["claude", "codex", "agy", "mytool", "vim"] {
        let p = d.join(t);
        std::fs::write(&p, format!("#!/bin/sh\nprintf '{t}'; for a in \"$@\"; do printf ' [%s]' \"$a\"; done; echo\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn have(shell: &str) -> bool {
    Command::new(shell).arg("-c").arg("exit 0").output().is_ok_and(|o| o.status.success())
}

/// Runs `lines` in `shell` after the hook, with `env` (what the holder gives) and fake tools first on the PATH: what they print.
fn run(shell: &str, env: &[(String, String)], lines: &[&str]) -> String {
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    tools(&bin);
    let (hook, define) = match shell {
        "zsh" => (ZSH, "_rapp_ai_define\n"),
        "bash" => (BASH, ""),
        _ => (FISH, ""),
    };
    let hp = d.path().join("hook");
    std::fs::write(&hp, hook).unwrap();
    let script = format!("source {}\n{define}{}\n", hp.display(), lines.join("\n"));
    let mut c = Command::new(shell);
    match shell {
        "zsh" => c.arg("-f"),
        "bash" => c.args(["--norc", "--noprofile"]),
        _ => c.args(["--no-config"]),
    };
    c.arg("-c").arg(script).env_clear().env("HOME", d.path()).env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    for (k, v) in env {
        c.env(k, v);
    }
    let o = c.output().unwrap();
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn cfg(text: &str) -> rapp_term::config::TermConfig {
    serde_json::from_str(text).unwrap()
}

fn shells() -> Vec<&'static str> {
    ["zsh", "bash", "fish"].into_iter().filter(|s| have(s)).collect()
}

#[test]
fn tools_with_a_way_get_the_line_once_and_only_for_a_session() {
    let mut env = ai_start::host_hint_env(&cfg("{}"), Some("host"), Some("work"));
    // The default model beside it, as a terminal has both.
    env.extend(ai_start::env(None));
    let h = format!("[{HOST_HINT}]");
    for sh in shells() {
        let o = run(sh, &env, &["claude", "claude -c", "claude mcp list", "claude --version", "claude --append-system-prompt mine", "codex resume --last", "codex -c developer_instructions=mine", "codex exec hi", "agy", "vim x"]);
        let l: Vec<&str> = o.lines().collect();
        assert_eq!(l.len(), 10, "{sh}: {o}");
        // 35: an `arg` tool and a `config` tool; after the default model.
        assert!(l[0].starts_with("claude [--model]") && l[0].ends_with(&format!("[--append-system-prompt] {h}")), "{sh}: {}", l[0]);
        // 39: taken up again (a resumed conversation): once.
        assert!(l[1].ends_with(&format!("[--append-system-prompt] {h} [-c]")) && l[1].matches(HOST_HINT).count() == 1, "{sh}: {}", l[1]);
        // 37: a subcommand, --version, the person's own: not added.
        assert_eq!(l[2], "claude [mcp] [list]", "{sh}");
        assert_eq!(l[3], "claude [--version]", "{sh}");
        assert_eq!(l[4].matches("--append-system-prompt").count(), 1, "{sh}: {}", l[4]);
        assert!(l[4].ends_with("[--append-system-prompt] [mine]"), "{sh}: {}", l[4]);
        assert!(l[5].contains(&format!("[-c] [developer_instructions={HOST_HINT}]")) && l[5].ends_with("[resume] [--last]"), "{sh}: {}", l[5]);
        assert_eq!(l[6].matches("developer_instructions").count(), 1, "{sh}: {}", l[6]);
        assert_eq!(l[7], "codex [exec] [hi]", "{sh}");
        // 36: a `none` row, and a tool not in the table: nothing.
        assert!(!l[8].contains(HOST_HINT), "{sh}: {}", l[8]);
        assert_eq!(l[9], "vim [x]", "{sh}");
    }
}

#[test]
fn no_line_without_a_host_in_the_hosts_terminal_or_switched_off() {
    for env in [
        ai_start::host_hint_env(&cfg("{}"), None, Some("work")),
        ai_start::host_hint_env(&cfg("{}"), Some("host"), Some("host")),
        ai_start::host_hint_env(&cfg(r#"{"hostHint":false}"#), Some("host"), None),
    ] {
        for sh in shells() {
            let o = run(sh, &env, &["claude", "codex"]);
            assert!(!o.contains("rApp") && !o.contains("append-system-prompt") && !o.contains("developer_instructions"), "{sh}: {o}");
            assert_eq!(o, "claude\ncodex\n", "{sh}");
        }
    }
}

/// 38: a row of the person's own in term.json, and their own words, in the next terminal.
#[test]
fn the_persons_own_rows_and_words() {
    let c = cfg(r#"{"hostHintText":"Ask the Host first.","hostHintTools":[{"tool":"mytool","how":"arg","name":"--system"},{"tool":"agy","how":"config","name":"rules"}]}"#);
    let env = ai_start::host_hint_env(&c, Some("host"), None);
    for sh in shells() {
        let o = run(sh, &env, &["mytool go", "mytool --help", "agy", "claude"]);
        let l: Vec<&str> = o.lines().collect();
        assert_eq!(l[0], "mytool [--system] [Ask the Host first.] [go]", "{sh}: {o}");
        assert_eq!(l[1], "mytool [--help]", "{sh}");
        assert_eq!(l[2], "agy [-c] [rules=Ask the Host first.]", "{sh}");
        assert_eq!(l[3], "claude [--append-system-prompt] [Ask the Host first.]", "{sh}");
    }
}

/// zsh: a function of the person's own of the same name, there before the first prompt, stays as it is.
#[test]
fn a_function_of_the_persons_own_stays() {
    if !have("zsh") {
        return;
    }
    let env = ai_start::host_hint_env(&cfg("{}"), Some("host"), None);
    let d = tempfile::tempdir().unwrap();
    let hp = d.path().join("hook");
    std::fs::write(&hp, ZSH).unwrap();
    let mut c = Command::new("zsh");
    c.args(["-f", "-c", &format!("claude() {{ echo mine \"$@\" }}\nsource {}\n_rapp_ai_define\nclaude x", hp.display())]).env_clear();
    for (k, v) in &env {
        c.env(k, v);
    }
    let o = String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned();
    assert_eq!(o, "mine x\n");
}
