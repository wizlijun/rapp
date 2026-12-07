//! OSC 7502 shell reports: what the hook scripts say about the shell (directory, virtual environments, the command
//! being run), and the state the holder keeps from them; and the hook files themselves, and how a shell is started
//! through them.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

/// The version of the hook files; bump it whenever one of them changes, so installed copies are written again.
pub const HOOK_V: u32 = 5;
#[cfg(unix)]
const ZSHENV: &str = include_str!("hook/zshenv");
#[cfg(unix)]
const RAPP_ZSH: &str = include_str!("hook/rapp.zsh");
const RAPP_BASH: &str = include_str!("hook/rapp.bash");
#[cfg(unix)]
const RAPP_FISH: &str = include_str!("hook/rapp.fish");
/// Each hook file and where it goes under `shell/`.
#[cfg(unix)]
const FILES: [(&str, &str); 4] =
    [("zsh/.zshenv", ZSHENV), ("rapp.zsh", RAPP_ZSH), ("rapp.bash", RAPP_BASH), ("rapp.fish", RAPP_FISH)];

/// Writes the hook files under `<term_dir>/shell/` (0700) unless that version is there already; the `shell/` dir.
/// Each file is written to a temporary name and renamed, so a shell starting meanwhile reads a whole file.
#[cfg(unix)]
pub fn install(term_dir: &Path) -> std::io::Result<PathBuf> {
    let dir = term_dir.join("shell");
    for d in [dir.clone(), dir.join("zsh")] {
        std::fs::create_dir_all(&d)?;
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))?;
    }
    let current = std::fs::read_to_string(dir.join(".v")).is_ok_and(|v| v.trim() == HOOK_V.to_string());
    if current && FILES.iter().all(|(p, _)| dir.join(p).is_file()) {
        return Ok(dir);
    }
    let v = HOOK_V.to_string();
    // `.v` last: it is there only once every file is.
    for (rel, body) in FILES.iter().copied().chain([(".v", v.as_str())]) {
        let path = dir.join(rel);
        let tmp = dir.join(format!("{rel}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, body)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    Ok(dir)
}

/// Writes `rapp.bash` under `<term_dir>\shell\` (private ACL) unless that version is there already.
#[cfg(windows)]
pub fn install(term_dir: &Path) -> std::io::Result<PathBuf> {
    let dir = term_dir.join("shell");
    std::fs::create_dir_all(&dir)?;
    rapp_net::private::dir(&dir)?;
    let v = HOOK_V.to_string();
    let current = std::fs::read_to_string(dir.join(".v")).is_ok_and(|s| s.trim() == v);
    if current && dir.join("rapp.bash").is_file() {
        return Ok(dir);
    }
    for (rel, body) in [("rapp.bash", RAPP_BASH), (".v", v.as_str())] {
        let path = dir.join(rel);
        let tmp = dir.join(format!("{rel}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, body)?;
        rapp_net::private::file(&tmp)?;
        if let Err(e) = super::local::imp::move_replace(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    Ok(dir)
}

/// Inline PowerShell / pwsh prompt hook (one line, no double quotes): wraps the existing `prompt` function,
/// emits OSC 7502 with the UTF-8 base64 current directory plus OSC 133;A before calling the original, prints
/// nothing else, and defines one function and one variable prefixed `__rapp`.
pub fn powershell_hook() -> String {
    "$global:__rapp_orig=(Get-Command prompt -CommandType Function -ErrorAction SilentlyContinue).ScriptBlock;function global:__rapp_emit{try{$p=$PWD.ProviderPath;if($p){[Console]::Write([char]27+']7502;state;cwd='+[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($p))+[char]7+[char]27+']133;A'+[char]7)}}catch{}};function global:prompt{__rapp_emit;if($global:__rapp_orig){&$global:__rapp_orig}else{'PS '+$PWD.ProviderPath+'> '}}".to_string()
}

fn is_git_bash(program: &str) -> bool {
    let lower = program.to_ascii_lowercase();
    lower.contains("\\git\\") || lower.contains("/git/")
}

/// What a restored terminal activates once its shell is up (from the snapshot).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restore {
    /// A venv's directory (`$VIRTUAL_ENV`).
    pub venv: Option<String>,
    /// A conda environment's prefix (`$CONDA_PREFIX`).
    pub conda: Option<String>,
}

/// How to start a shell through the hook: its arguments (replacing the command's own), and the environment to set
/// and to take away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub args: Vec<String>,
    pub set: Vec<(String, String)>,
    pub unset: Vec<String>,
}

/// The variables the hook files act on; whichever is not set here is taken away, so a stray one from outside is
/// never taken for ours.
const HOOK_VARS: [&str; 4] = ["RAPP_ZDOTDIR", "RAPP_BASH_LOGIN", "RAPP_RESTORE_VENV", "RAPP_RESTORE_CONDA"];

/// How to start `command` (`[shell, "-l"]` or `[shell]`) with the hook in `hook_dir`; none for any other shell or
/// arguments. `env_zdotdir` is the `ZDOTDIR` the shell would have had.
pub fn launch(command: &[String], hook_dir: &Path, env_zdotdir: Option<&str>, restore: Option<&Restore>) -> Option<Launch> {
    let (program, rest) = command.split_first()?;
    let login = match rest {
        [] => false,
        [l] if l == "-l" => true,
        _ => return None,
    };
    let at = |f: &str| hook_dir.join(f).to_string_lossy().into_owned();
    let mut set: Vec<(String, String)> = Vec::new();
    let base = program.rsplit(['/', '\\']).next()?;
    let args: Vec<String> = match base {
        "zsh" => {
            set.push(("ZDOTDIR".into(), at("zsh")));
            if let Some(z) = env_zdotdir {
                set.push(("RAPP_ZDOTDIR".into(), z.into()));
            }
            rest.to_vec()
        }
        // bash refuses --init-file for a login shell: the hook reads the login files itself.
        "bash" => {
            if login {
                set.push(("RAPP_BASH_LOGIN".into(), "1".into()));
            }
            vec!["--init-file".into(), at("rapp.bash"), "-i".into()]
        }
        // -C runs after the user's config. In fish's single quotes only a backslash and a quote need escaping.
        "fish" => {
            let quoted = at("rapp.fish").replace('\\', "\\\\").replace('\'', "\\'");
            let mut a = if login { vec!["-l".to_string()] } else { vec![] };
            a.extend(["-C".to_string(), format!("source '{quoted}'")]);
            a
        }
        b if !login && (b.eq_ignore_ascii_case("powershell.exe") || b.eq_ignore_ascii_case("pwsh.exe")) => {
            vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), powershell_hook()]
        }
        b if b.eq_ignore_ascii_case("bash.exe") && is_git_bash(program) => {
            if login {
                set.push(("RAPP_BASH_LOGIN".into(), "1".into()));
            }
            vec!["--init-file".into(), at("rapp.bash").replace('\\', "/"), "-i".into()]
        }
        _ => return None,
    };
    if let Some(r) = restore {
        if let Some(v) = &r.venv {
            set.push(("RAPP_RESTORE_VENV".into(), v.clone()));
        }
        if let Some(c) = &r.conda {
            set.push(("RAPP_RESTORE_CONDA".into(), c.clone()));
        }
    }
    let unset = HOOK_VARS.iter().filter(|k| set.iter().all(|(s, _)| s != *k)).map(|k| k.to_string()).collect();
    Some(Launch { args, set, unset })
}

/// One decoded OSC 7502 report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// `norun`: the hook reports no runs (bash stepped back for a DEBUG trap already set).
    State { cwd: Option<String>, venv: Option<String>, conda: Option<String>, conda_name: Option<String>, norun: bool },
    Run(String),
}

fn b64(s: &[u8]) -> Option<String> {
    String::from_utf8(STANDARD.decode(s).ok()?).ok()
}

/// Parses what follows `7502;` up to the terminator: `state;cwd=<b64>;venv=<b64>;...` or `run;<b64>`.
pub fn parse_report(body: &[u8]) -> Option<Report> {
    let (kind, rest) = match body.iter().position(|&c| c == b';') {
        Some(i) => (&body[..i], &body[i + 1..]),
        None => (body, &body[body.len()..]),
    };
    match kind {
        b"run" => b64(rest).map(Report::Run),
        b"state" => {
            let (mut cwd, mut venv, mut conda, mut conda_name, mut norun) = (None, None, None, None, false);
            for field in rest.split(|&c| c == b';').filter(|f| !f.is_empty()) {
                let i = field.iter().position(|&c| c == b'=')?;
                let (k, v) = (&field[..i], &field[i + 1..]);
                let value = if v.is_empty() { None } else { Some(b64(v)?) };
                match k {
                    b"cwd" => cwd = value,
                    b"venv" => venv = value,
                    b"conda" => conda = value,
                    b"conda_name" => conda_name = value,
                    b"norun" => norun = value.as_deref() == Some("1"),
                    _ => {}
                }
            }
            Some(Report::State { cwd, venv, conda, conda_name, norun })
        }
        _ => None,
    }
}

/// What the holder knows about the shell it runs.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct ShellState {
    /// True after the first 7502 report: the hook is in place.
    pub hooked: bool,
    pub cwd: Option<String>,
    pub venv: Option<String>,
    pub conda: Option<String>,
    pub conda_name: Option<String>,
    /// The raw command line between `run` and the next prompt.
    pub running: Option<String>,
    /// The restored command still waiting for the user.
    pub pending: Option<String>,
    /// The hook said it reports no runs; once said, it holds for the shell.
    pub norun: bool,
    /// The hook marked a new command line and nothing has gone in since. What was typed before the mark came is not
    /// seen. Never true without the hook.
    pub empty: bool,
    /// The hook has marked a line.
    pub marked: bool,
    /// A restored command is still to be pre-typed.
    pub prefill: bool,
    /// It was pre-typed before the hook's first mark (at some other mark): that mark's line is not empty.
    pub early: bool,
    pub ctrl_o: CtrlO,
}

/// What Ctrl-O does to the lines: bash (and zsh) runs the line and puts the next one of the history in the new line.
/// bash does so after the hook's mark, where no hook can see it.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum CtrlO {
    #[default]
    No,
    /// Pressed, not for a program: the next line marked will be filled.
    Pressed,
    /// That line was marked. Lines are not empty until it is run or dropped (the key may have been held down).
    Filled,
}

impl ShellState {
    pub fn apply(&mut self, r: Report) {
        self.hooked = true;
        match r {
            Report::Run(c) => {
                self.running = Some(c);
                self.pending = None;
                self.empty = false;
            }
            Report::State { cwd, venv, conda, conda_name, norun } => {
                self.norun |= norun;
                self.cwd = cwd;
                self.venv = venv;
                self.conda = conda;
                self.conda_name = conda_name;
            }
        }
    }

    /// A prompt was drawn: whatever ran is done. Only meaningful once the hook reports. Only the hook's `own` mark
    /// says that the line is a new one: a prompt can carry a mark too, and is drawn again under a line being edited
    /// (what was typed does not tell: Enter can pick a line from a list, or be part of a pasted text).
    pub fn prompt(&mut self, own: bool) {
        if self.hooked {
            self.running = None;
            if own {
                if self.ctrl_o == CtrlO::Pressed {
                    self.ctrl_o = CtrlO::Filled;
                }
                self.empty = !std::mem::take(&mut self.early) && self.ctrl_o == CtrlO::No;
                self.marked = true;
            }
        }
    }

    /// `bytes` go to the pty: the line is not empty any more, until the hook marks the next.
    pub fn typed(&mut self, bytes: &[u8]) {
        self.empty = false;
        for b in bytes {
            match b {
                0x0f if self.running.is_none() => self.ctrl_o = CtrlO::Pressed,
                b'\r' | b'\n' | 0x03 if self.ctrl_o == CtrlO::Filled => self.ctrl_o = CtrlO::No,
                _ => {}
            }
        }
    }

    /// The restored command goes to the pty.
    pub fn pre_typed(&mut self) {
        self.early = !self.marked;
        self.empty = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn state_report_parses_fields() {
        assert_eq!(
            parse_report(b"state;cwd=L1VzZXJzL2I=;venv="),
            Some(Report::State { cwd: Some("/Users/b".into()), venv: None, conda: None, conda_name: None, norun: false })
        );
    }

    #[test]
    fn state_report_says_when_runs_are_not_reported() {
        // "1" in base64; a key this side does not know is passed over.
        let r = parse_report(b"state;cwd=L1VzZXJzL2I=;norun=MQ==;later=eA==").unwrap();
        assert_eq!(r, Report::State { cwd: Some("/Users/b".into()), venv: None, conda: None, conda_name: None, norun: true });
        let mut s = ShellState::default();
        s.apply(r);
        assert!(s.hooked && s.norun);
        // It stays said: a later report without it does not take it back.
        s.apply(parse_report(b"state;cwd=L3Q=").unwrap());
        assert!(s.norun);
        let mut s = ShellState::default();
        s.apply(parse_report(b"state;cwd=L3Q=;norun=").unwrap());
        assert!(s.hooked && !s.norun);
    }

    #[test]
    fn run_report_parses() {
        assert_eq!(parse_report(b"run;Y2xhdWRlIC1j"), Some(Report::Run("claude -c".into())));
    }

    #[test]
    fn bad_base64_and_unknown_kind_are_none() {
        assert_eq!(parse_report(b"run;!!!"), None);
        assert_eq!(parse_report(b"weird;x"), None);
        assert_eq!(parse_report(b"state;cwd=/plain"), None);
    }

    #[test]
    fn prompt_clears_running_only_when_hooked() {
        let mut s = ShellState { running: Some("x".into()), ..Default::default() };
        s.prompt(false);
        assert_eq!(s.running.as_deref(), Some("x"));
        s.apply(Report::State { cwd: None, venv: None, conda: None, conda_name: None, norun: false });
        assert!(s.hooked);
        s.prompt(false);
        assert_eq!(s.running, None);
    }

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|x| x.to_string()).collect()
    }

    fn pair(k: &str, val: &str) -> (String, String) {
        (k.to_string(), val.to_string())
    }

    #[test]
    #[cfg(unix)]
    fn zsh_launch_sets_zdotdir_and_keeps_old() {
        let l = launch(&v(&["/bin/zsh", "-l"]), Path::new("/h"), Some("/u/z"), None).unwrap();
        assert_eq!(l.args, v(&["-l"]));
        assert!(l.set.contains(&pair("ZDOTDIR", "/h/zsh")), "{l:?}");
        assert!(l.set.contains(&pair("RAPP_ZDOTDIR", "/u/z")), "{l:?}");
        assert!(!l.unset.contains(&"RAPP_ZDOTDIR".to_string()), "{l:?}");
        // An empty value is a value, kept as it was.
        let l = launch(&v(&["zsh"]), Path::new("/h"), Some(""), None).unwrap();
        assert_eq!(l.args, Vec::<String>::new());
        assert!(l.set.contains(&pair("RAPP_ZDOTDIR", "")), "{l:?}");
    }

    #[test]
    #[cfg(unix)]
    fn zsh_launch_without_old_zdotdir_sets_no_rapp_zdotdir() {
        let l = launch(&v(&["/bin/zsh", "-l"]), Path::new("/h"), None, None).unwrap();
        assert!(l.set.contains(&pair("ZDOTDIR", "/h/zsh")), "{l:?}");
        assert!(l.set.iter().all(|(k, _)| k != "RAPP_ZDOTDIR"), "{l:?}");
        // A stray one from outside would be taken as the user's: it goes.
        assert!(l.unset.contains(&"RAPP_ZDOTDIR".to_string()), "{l:?}");
    }

    #[test]
    #[cfg(unix)]
    fn bash_launch_drops_login_flag() {
        let l = launch(&v(&["/bin/bash", "-l"]), Path::new("/h"), Some("/u/z"), None).unwrap();
        assert_eq!(l.args, v(&["--init-file", "/h/rapp.bash", "-i"]));
        assert!(l.set.contains(&pair("RAPP_BASH_LOGIN", "1")), "{l:?}");
        // No login flag: no login files, and no stray RAPP_BASH_LOGIN from outside either.
        let l = launch(&v(&["bash"]), Path::new("/h"), None, None).unwrap();
        assert_eq!(l.args, v(&["--init-file", "/h/rapp.bash", "-i"]));
        assert!(l.set.iter().all(|(k, _)| k != "RAPP_BASH_LOGIN"), "{l:?}");
        assert!(l.unset.contains(&"RAPP_BASH_LOGIN".to_string()), "{l:?}");
    }

    #[test]
    #[cfg(unix)]
    fn fish_launch_quotes_path() {
        let l = launch(&v(&["/opt/my shells/fish", "-l"]), Path::new(r"/h/it's\x"), None, None).unwrap();
        assert_eq!(l.args, v(&["-l", "-C", r"source '/h/it\'s\\x/rapp.fish'"]));
        let l = launch(&v(&["fish"]), Path::new("/h"), None, None).unwrap();
        assert_eq!(l.args, v(&["-C", "source '/h/rapp.fish'"]));
    }

    #[test]
    fn other_shells_and_commands_get_no_hook() {
        for c in [&["sh", "-l"][..], &["nu"], &["zsh", "-c", "x"], &["claude"], &["/bin/bash", "-l", "-x"], &[]] {
            assert_eq!(launch(&v(c), Path::new("/h"), None, None), None, "{c:?}");
        }
    }

    #[test]
    fn restore_goes_into_the_environment_and_stray_ones_go() {
        let r = Restore { venv: Some("/p/v".into()), conda: Some("/c/e".into()) };
        let l = launch(&v(&["zsh", "-l"]), Path::new("/h"), None, Some(&r)).unwrap();
        assert!(l.set.contains(&pair("RAPP_RESTORE_VENV", "/p/v")) && l.set.contains(&pair("RAPP_RESTORE_CONDA", "/c/e")), "{l:?}");
        let r = Restore { venv: Some("/p/v".into()), conda: None };
        for l in [
            launch(&v(&["bash", "-l"]), Path::new("/h"), None, Some(&r)).unwrap(),
            launch(&v(&["fish", "-l"]), Path::new("/h"), None, None).unwrap(),
        ] {
            assert!(l.set.iter().all(|(k, _)| k != "RAPP_RESTORE_CONDA"), "{l:?}");
            assert!(l.unset.contains(&"RAPP_RESTORE_CONDA".to_string()), "{l:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn install_rewrites_on_version_change() {
        let d = tempfile::tempdir().unwrap();
        let dir = install(d.path()).unwrap();
        assert_eq!(dir, d.path().join("shell"));
        let read = |p: &str| std::fs::read_to_string(dir.join(p)).unwrap();
        assert_eq!(read("zsh/.zshenv"), ZSHENV);
        assert_eq!(read("rapp.zsh"), RAPP_ZSH);
        assert_eq!(read("rapp.bash"), RAPP_BASH);
        assert_eq!(read("rapp.fish"), RAPP_FISH);
        assert_eq!(read(".v"), HOOK_V.to_string());
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join("zsh"))), (0o700, 0o700));
        // The same version: what is there stays.
        std::fs::write(dir.join("rapp.zsh"), "old").unwrap();
        install(d.path()).unwrap();
        assert_eq!(read("rapp.zsh"), "old");
        // Another version: all of it is written again.
        std::fs::write(dir.join(".v"), "0").unwrap();
        install(d.path()).unwrap();
        assert_eq!((read("rapp.zsh"), read(".v")), (RAPP_ZSH.to_string(), HOOK_V.to_string()));
        // A file gone is written again too.
        std::fs::remove_file(dir.join("rapp.bash")).unwrap();
        install(d.path()).unwrap();
        assert_eq!(read("rapp.bash"), RAPP_BASH);
        // No temporary files left behind.
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 5, "{names:?}");
    }

    #[test]
    fn run_clears_pending() {
        let mut s = ShellState { pending: Some("claude -c".into()), ..Default::default() };
        s.apply(Report::Run("ls".into()));
        assert_eq!((s.pending, s.running.as_deref()), (None, Some("ls")));
    }

    #[test]
    fn a_marked_line_is_empty_until_something_goes_in() {
        let mut s = ShellState::default();
        s.prompt(true);
        assert!(!s.empty, "no hook: never known to be empty");
        s.apply(parse_report(b"state;cwd=L3Q=").unwrap());
        assert!(!s.empty, "a report is no prompt");
        s.prompt(true);
        assert!(s.empty);
        s.typed(b"x");
        assert!(!s.empty);
        s.prompt(true);
        assert!(s.empty);
        // A run whose typing was not seen.
        s.apply(Report::Run("ls".into()));
        assert!(!s.empty);
        s.prompt(true);
        assert!(s.empty);
    }

    #[test]
    fn only_the_hooks_own_mark_empties_the_line() {
        let mut s = ShellState { hooked: true, running: Some("ls".into()), ..Default::default() };
        s.prompt(false);
        assert_eq!((s.empty, s.running.take()), (false, None), "it still ends the run");
        s.prompt(true);
        // The prompt's own mark, right behind the hook's.
        s.prompt(false);
        assert!(s.empty);
        s.typed(b"x");
        s.prompt(false);
        assert!(!s.empty);
    }

    #[test]
    fn a_line_after_ctrl_o_is_not_empty_until_it_is_run() {
        let at_prompt = || ShellState { hooked: true, marked: true, empty: true, ..Default::default() };
        let run = |s: &mut ShellState| s.apply(Report::Run("ls".into()));
        let mut s = at_prompt();
        s.typed(b"\x1b[A\x0f");
        run(&mut s);
        s.prompt(true);
        assert!(!s.empty);
        s.typed(b"\r");
        s.prompt(true);
        assert!(s.empty);
        // Held down: the second came while the first line ran.
        s.typed(b"\x0f");
        run(&mut s);
        s.typed(b"\x0f");
        s.prompt(true);
        run(&mut s);
        s.prompt(true);
        assert!(!s.empty);
        s.typed(b"\x03");
        s.prompt(true);
        assert!(s.empty);
        // Enter for the program that Ctrl-O ran does not run the line waiting behind it.
        s.typed(b"\x0f");
        run(&mut s);
        s.typed(b"y\r");
        s.prompt(true);
        assert!(!s.empty);
        // In a program the key is the program's.
        let mut s = at_prompt();
        s.typed(b"claude\r");
        run(&mut s);
        s.typed(b"\x0f");
        s.prompt(true);
        assert!(s.empty);
    }

    #[test]
    fn a_command_pre_typed_before_the_hooks_mark_fills_that_line() {
        let mut s = ShellState { hooked: true, ..Default::default() };
        s.prompt(false);
        s.pre_typed();
        s.prompt(true);
        assert!(!s.empty);
        s.typed(b"x");
        s.prompt(true);
        assert!(s.empty);
        // After it: the next mark is the next line's.
        let mut s = ShellState { hooked: true, ..Default::default() };
        s.prompt(true);
        s.pre_typed();
        assert!(!s.empty);
        s.prompt(true);
        assert!(s.empty);
    }

    #[test]
    fn powershell_hook_is_one_line_and_quotes_safely() {
        let hook = powershell_hook();
        assert!(!hook.contains('\n') && !hook.contains('\r'), "hook must be one line");
        assert!(!hook.contains('"'), "hook must contain no unescaped double quotes");
        for ps in [
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            r"C:\Program Files\PowerShell\7\pwsh.exe",
        ] {
            let l = launch(&v(&[ps]), Path::new("/h"), None, None).unwrap();
            assert_eq!(l.args, v(&["-NoLogo", "-NoExit", "-Command", &hook]));
        }
        assert_eq!(launch(&v(&[r"C:\Windows\System32\cmd.exe"]), Path::new("/h"), None, None), None);
        assert_eq!(launch(&v(&[r"C:\Windows\System32\bash.exe"]), Path::new("/h"), None, None), None);
        let gb = launch(&v(&[r"C:\Program Files\Git\bin\bash.exe", "-l"]), Path::new("/h"), None, None).unwrap();
        assert_eq!(gb.args, v(&["--init-file", "/h/rapp.bash", "-i"]));
        assert!(gb.set.contains(&pair("RAPP_BASH_LOGIN", "1")));
        // A directory with a single quote, a space, and Chinese survives the base64 encode/decode in parse_report.
        let tricky = r"C:\Users\it's 中文\my project";
        let payload = format!("state;cwd={}", STANDARD.encode(tricky.as_bytes()));
        assert_eq!(
            parse_report(payload.as_bytes()),
            Some(Report::State { cwd: Some(tricky.into()), venv: None, conda: None, conda_name: None, norun: false })
        );
    }
}
