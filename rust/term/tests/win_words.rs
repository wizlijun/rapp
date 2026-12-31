#![cfg(windows)]
//! win-host-launch: a line from `pty::win_words`, run by the real Windows PowerShell 5.1, PowerShell 7 (when it is
//! there) and cmd, hands this test binary its words exactly. The binary is its own program: `echo_child` writes the
//! words after `--` to the file `RAPP_WORDS_OUT` names.

use base64::Engine;
use rapp_term::pty::win_words::{cd_and_run, cmd_line, ps_call, ps_quote, WinShell};
use rapp_term::serve::commands::quote_words_for;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const OUT: &str = "RAPP_WORDS_OUT";

/// agy's settings as the Host settings page writes them.
const AGY: &str = r#"{"agentMode":"accept-edits","enableTerminalSandbox":false,"toolPermission":"request-review","permissions":{"allow":["command(rapp)"]}}"#;

const WORDS: [&str; 17] = [
    AGY,
    r#"{"a": "b c"}"#,
    r#"instructions="be brief""#,
    "a b",
    r"C:\a b\",
    r"C:\a\",
    "",
    "\"",
    r#"a\\"b"#,
    "it's",
    "it\u{2019}s",
    "a&b",
    "(x)",
    "^",
    "中 文",
    "50%",
    r#"p="a | 50%""#,
];

#[test]
fn echo_child() {
    let Some(out) = std::env::var_os(OUT) else { return };
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == "--").expect("--");
    std::fs::write(&out, serde_json::to_vec(&args[at + 1..]).unwrap()).unwrap();
    let cwd = std::env::current_dir().unwrap();
    std::fs::write(PathBuf::from(out).with_extension("cwd"), cwd.to_string_lossy().as_bytes()).unwrap();
}

/// What this binary is run with to be `echo_child`, then `words`.
fn argv(words: &[&str]) -> Vec<String> {
    let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    let mut v = vec![me, "--exact".into(), "echo_child".into(), "--nocapture".into(), "--".into()];
    v.extend(words.iter().map(|w| w.to_string()));
    v
}

fn got(out: &Path) -> Vec<String> {
    let words = serde_json::from_slice(&std::fs::read(out).expect("the child ran")).unwrap();
    std::fs::remove_file(out).unwrap();
    words
}

fn ps_cmd(exe: &Path, line: &str, out: &Path) -> Command {
    ps_cmd_with(exe, line, out, "Bypass")
}

/// `policy`: the execution policy for this one PowerShell.
fn ps_cmd_with(exe: &Path, line: &str, out: &Path, policy: &str) -> Command {
    let utf16: Vec<u8> = line.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let enc = base64::engine::general_purpose::STANDARD.encode(utf16);
    let mut c = Command::new(exe);
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", policy, "-EncodedCommand", &enc]).env(OUT, out);
    c
}

fn ps(exe: &Path, line: &str, out: &Path) -> Vec<String> {
    let st = ps_cmd(exe, line, out).status().unwrap();
    assert!(st.success(), "{line}");
    got(out)
}

/// Each shell that is here: Windows PowerShell, and pwsh when it is installed.
fn shells() -> Vec<(PathBuf, WinShell, &'static str)> {
    let mut v = vec![(windows_powershell(), WinShell::WindowsPowerShell, "powershell")];
    v.extend(pwsh().map(|p| (p, WinShell::Pwsh, "pwsh")));
    v
}

fn pwsh() -> Option<PathBuf> {
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from)?;
    let dir = std::fs::read_dir(pf.join("PowerShell")).ok()?;
    dir.flatten().map(|d| d.path().join("pwsh.exe")).find(|p| p.is_file())
}

fn windows_powershell() -> PathBuf {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

#[test]
fn windows_powershell_hands_on_each_word() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("words.json");
    for w in WORDS {
        let argv = argv(&["--settings", w]);
        // 5.1 cannot take a `%` after `--%`: such a line is not written.
        let Some(call) = ps_call(&argv, Some(WinShell::WindowsPowerShell)) else { continue };
        assert_eq!(ps(&windows_powershell(), &call.text, &out), ["--settings", w], "{w:?}: {}", call.text);
    }
}

#[test]
fn pwsh_hands_on_each_word() {
    let Some(exe) = pwsh() else {
        eprintln!("no pwsh.exe: skipped");
        return;
    };
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("words.json");
    for w in WORDS {
        let argv = argv(&["--settings", w]);
        let call = ps_call(&argv, Some(WinShell::Pwsh)).unwrap();
        assert_eq!(ps(&exe, &call.text, &out), ["--settings", w], "{w:?}: {}", call.text);
    }
}

/// A program that is a `.cmd` (npm's claude.cmd, codex.cmd): PowerShell 7.3+ passes its words in Legacy, and cmd reads
/// them once more. Words without cmd's own characters.
#[test]
fn a_cmd_file_gets_the_json_from_each_powershell() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("words.json");
    let shim = d.path().join("echo-words.cmd");
    std::fs::write(&shim, format!("@\"{}\" %*\r\n", std::env::current_exe().unwrap().display())).unwrap();
    for (exe, shell, _) in shells() {
        for w in [AGY, r#"{"a": "b c"}"#, "a b"] {
            let mut argv = argv(&["--settings", w]);
            argv[0] = shim.to_string_lossy().into_owned();
            let call = ps_call(&argv, Some(shell)).unwrap();
            assert_eq!(ps(&exe, &call.text, &out), ["--settings", w], "{shell:?} {w:?}: {}", call.text);
        }
    }
}

#[test]
fn cmd_hands_on_each_word() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("words.json");
    for w in WORDS {
        let Some(line) = cmd_line(&argv(&["--settings", w])) else { continue };
        let st = Command::new("cmd.exe").raw_arg(format!("/d /s /c \"{line}\"")).env(OUT, &out).status().unwrap();
        assert!(st.success(), "{line}");
        assert_eq!(got(&out), ["--settings", w], "{w:?}: {line}");
    }
}

/// The Host's start line (`cd_and_run`): it runs the program in the directory, and not at all when there is none.
#[test]
fn the_start_line_goes_to_the_directory_or_runs_nothing() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("words.json");
    let here = d.path().join("host dir");
    std::fs::create_dir(&here).unwrap();
    let gone = d.path().join("gone");
    for (exe, _, name) in shells() {
        // Plain, Legacy and `--%` (5.1) lines.
        for w in ["plain", AGY, r#"instructions="be brief""#] {
            let argv = argv(&["--settings", w]);
            let line = cd_and_run(&here.to_string_lossy(), &argv, Some(name));
            assert_eq!(ps(&exe, &line, &out), ["--settings", w], "{name} {w:?}: {line}");
            let cwd = std::fs::read_to_string(out.with_extension("cwd")).unwrap();
            assert_eq!(Path::new(&cwd).canonicalize().unwrap(), here.canonicalize().unwrap(), "{name}: {line}");
            let line = cd_and_run(&gone.to_string_lossy(), &argv, Some(name));
            let _ = ps_cmd(&exe, &line, &out).status().unwrap();
            assert!(!out.exists(), "{name} ran it without the directory: {line}");
        }
    }
}

/// A program found by name that is a script next to a `.cmd` (as npm writes `claude.ps1` and `claude.cmd`): every line
/// gets its words to the program, the `--%` one through the `.cmd`.
#[test]
fn a_program_with_a_ps1_beside_its_cmd_gets_its_words() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("words.json");
    let bin = d.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let me = std::env::current_exe().unwrap();
    std::fs::write(bin.join("echo-words.cmd"), format!("@\"{}\" %*\r\n", me.display())).unwrap();
    std::fs::write(bin.join("echo-words.ps1"), format!("& '{}' $args\r\n", me.display().to_string().replace('\'', "''"))).unwrap();
    let path = format!("{};{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    for (exe, shell, _) in shells() {
        for w in [AGY, r#"{"a": "b c"}"#, r#"instructions="be brief""#, "a b"] {
            let mut argv = argv(&["--settings", w]);
            argv[0] = "echo-words".into();
            let call = ps_call(&argv, Some(shell)).unwrap();
            let st = ps_cmd(&exe, &call.text, &out).env("PATH", &path).status().unwrap();
            assert!(st.success(), "{}", call.text);
            assert_eq!(got(&out), ["--settings", w], "{shell:?} {w:?}: {}", call.text);
        }
    }
}

/// WinMan 2026-12-31: npm's `claude.ps1` comes before `claude.cmd` by name, and Windows' own execution policy,
/// Restricted, refuses the script. Every line, the plain one too, runs the `.cmd` there, and the old line did not.
#[test]
fn a_bare_name_runs_its_cmd_where_scripts_are_restricted() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("words.json");
    let bin = d.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let here = d.path().join("host dir");
    std::fs::create_dir(&here).unwrap();
    let me = std::env::current_exe().unwrap();
    std::fs::write(bin.join("echo-words.cmd"), format!("@\"{}\" %*\r\n", me.display())).unwrap();
    std::fs::write(bin.join("echo-words.ps1"), format!("& {} $args\r\n", ps_quote(&me.display().to_string()))).unwrap();
    let path = format!("{};{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let mut prefix = argv(&[]);
    prefix[0] = "echo-words".into();
    let run = |exe: &Path, line: &str| -> Option<Vec<String>> {
        let _ = ps_cmd_with(exe, line, &out, "Restricted").env("PATH", &path).status().unwrap();
        out.exists().then(|| got(&out))
    };
    for (exe, shell, name) in shells() {
        // What 0.15.303 typed for a plain start: the script, refused.
        let old = format!("& 'echo-words' {}", prefix[1..].iter().map(|w| ps_quote(w)).collect::<Vec<_>>().join(" "));
        assert_eq!(run(&exe, &old), None, "{name}: the script ran under Restricted: {old}");
        for words in [&["--resume", "u-1"][..], &["--settings", AGY], &["-c", r#"instructions="be brief""#]] {
            let mut argv = prefix.clone();
            argv.extend(words.iter().map(|w| w.to_string()));
            let lines = [
                ps_call(&argv, Some(shell)).unwrap().text,
                cd_and_run(&here.to_string_lossy(), &argv, Some(name)),
                quote_words_for(&argv, &exe.to_string_lossy()).unwrap(),
            ];
            for line in lines {
                assert_eq!(run(&exe, &line), Some(words.iter().map(|w| w.to_string()).collect()), "{name}: {line}");
            }
        }
        // No such program: the name as it is, which PowerShell says it does not know.
        let line = ps_call(&["no-such-program-rapp".to_string()], Some(shell)).unwrap().text;
        let o = ps_cmd_with(&exe, &line, &out, "Restricted").output().unwrap();
        let text = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        assert!(text.contains("no-such-program-rapp"), "{name}: {text}");
    }
}
