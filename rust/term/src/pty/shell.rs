//! OSC 7502 shell reports: what the hook scripts say about the shell (directory, virtual environments, the command
//! being run), and the state the holder keeps from them; and the hook files themselves, and how a shell is started
//! through them.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

/// The version of the hook files; bump it whenever one of them changes, so installed copies are written again.
pub const HOOK_V: u32 = 8;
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
/// emits OSC 7502 with the UTF-8 base64 current directory plus OSC 133;A;rapp=1 before calling the original, prints
/// nothing else, and defines one function and one variable prefixed `__rapp`.
pub fn powershell_hook() -> String {
    "$global:__rapp_orig=(Get-Command prompt -CommandType Function -ErrorAction SilentlyContinue).ScriptBlock;function global:__rapp_emit{try{$p=$PWD.ProviderPath;if($p){[Console]::Write([char]27+']7502;state;cwd='+[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($p))+[char]7+[char]27+']133;A;rapp=1'+[char]7)}}catch{}};function global:prompt{__rapp_emit;if($global:__rapp_orig){&$global:__rapp_orig}else{'PS '+$PWD.ProviderPath+'> '}}".to_string()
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

impl Launch {
    /// The launch with `vars` set too; whichever of `names` is not among them is taken away, so a stray one from outside is
    /// never taken for ours.
    pub fn with_env(mut self, vars: Vec<(String, String)>, names: &[String]) -> Launch {
        for n in names.iter().filter(|n| vars.iter().all(|(k, _)| k != *n)) {
            if !self.unset.contains(n) {
                self.unset.push(n.clone());
            }
        }
        self.unset.retain(|u| vars.iter().all(|(k, _)| k != u));
        self.set.extend(vars);
        self
    }
}

/// What keeps the startup files of a shell framework from asking something before the first prompt (term-commands spec §15.2),
/// in the environment of every terminal rapp-term starts, never in the person's own files. oh-my-zsh and oh-my-bash do not
/// check for updates with `DISABLE_AUTO_UPDATE=true` (oh-my-zsh only when no `zstyle ':omz:update' mode` is set: that one
/// comes first); Powerlevel10k does not start its configuration wizard with any `POWERLEVEL9K_` variable set, this one
/// included. Never `DISABLE_UPDATE_PROMPT`: that updates without asking.
pub const QUIET_START: [(&str, &str); 2] = [("DISABLE_AUTO_UPDATE", "true"), ("POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD", "true")];

/// [`QUIET_START`] but those the environment has already (`has`): a value of the person's own stays.
pub fn quiet_start(has: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    QUIET_START.iter().filter(|(k, _)| !has(k)).map(|(k, v)| (k.to_string(), v.to_string())).collect()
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
    /// `need`: a function of the hook did not start what was asked and waits for the person (model tier spec §3: codex
    /// that cannot use its default model); the words say why.
    Need(String),
}

/// The most characters of a [`Report::Need`] kept.
pub const NEED_MAX: usize = 300;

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
        b"need" => {
            let t: String = b64(rest)?.chars().filter(|c| !c.is_control()).take(NEED_MAX).collect();
            Some(Report::Need(t.trim().to_string())).filter(|r| !matches!(r, Report::Need(t) if t.is_empty()))
        }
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

pub const CTRL_O: u8 = 0x0f;

/// What the holder knows about the shell it runs.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct ShellState {
    /// The shell was started through the hook, which may not have reported yet.
    pub hook: bool,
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
    /// What its program had reported to be taken up again with (OSC 7577), if it did, also when that could not be typed
    /// this time. Goes at the next run like `pending`, which may be none beside it, or when a program reports.
    pub pending_resume: Option<super::saved::Resume>,
    /// The hook said it reports no runs; once said, it holds for the shell.
    pub norun: bool,
    /// The hook marked a new command line and nothing has gone in since. Never true without the hook.
    pub empty: bool,
    /// The hook has marked a line.
    pub marked: bool,
    /// A restored command is still to be pre-typed.
    pub prefill: bool,
    /// It was pre-typed before the hook's first mark (at some other mark): that mark's line is not empty.
    pub early: bool,
    /// How many Ctrl-O went to bash whose new line is still to be marked. bash runs the line and puts the next one
    /// of the history in the new one, after the hook's mark, where no hook can see it.
    pub ctrl_o: u32,
    /// A Ctrl-O filled the line, and no Enter or ^C has gone to it since.
    pub filled: bool,
    /// The last line typed ahead of its prompt has no end yet: the prompt that comes is not empty, however many whole
    /// lines are run before it. Any Enter ends it, also one typed at that prompt or into a program that got the text, but for one
    /// behind a backslash.
    pub half: bool,
    /// The last thing typed is a backslash that is not behind another.
    pub backslash: bool,
    /// The hook reported a run and has not marked a new line since. `running` is over at any mark, also one of a shell
    /// inside that run (`ssh`, a nested one); this is not.
    pub ran: bool,
    /// How many runs and new lines the hook has reported: its part of [`St::seq`](super::st::St::seq).
    pub turns: u64,
    /// Why the shell waits for the person ([`Report::Need`]), until the next command runs or a program comes to the front.
    pub need: Option<String>,
}

impl ShellState {
    pub fn apply(&mut self, r: Report) {
        self.hooked = true;
        match r {
            Report::Run(c) => {
                self.need = None;
                self.running = Some(c);
                self.pending = None;
                self.pending_resume = None;
                self.empty = false;
                self.ran = true;
                self.turns += 1;
            }
            Report::Need(why) => self.need = Some(why),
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
                if self.ctrl_o > 0 {
                    self.ctrl_o -= 1;
                    self.filled = true;
                }
                self.empty = !std::mem::take(&mut self.early) && !self.filled && !self.half;
                self.marked = true;
                self.ran = false;
                self.turns += 1;
            }
        }
    }

    /// `bytes` go to the pty: the line is not empty any more, until the hook marks the next. `to_bash`: a Ctrl-O
    /// in them is for bash at its prompt, not for a program. With a Ctrl-O still at work, Enter is for what it ran.
    /// Those from `ahead` on are typed ahead: they wait in the terminal driver for whoever reads next.
    pub fn typed(&mut self, bytes: &[u8], to_bash: bool, ahead: usize) {
        self.empty = false;
        for (i, b) in bytes.iter().enumerate() {
            match b {
                &CTRL_O if to_bash => self.ctrl_o = self.ctrl_o.saturating_add(1),
                b'\r' | b'\n' | 0x03 if self.ctrl_o == 0 => self.filled = false,
                _ => {}
            }
            let escaped = self.backslash;
            self.backslash = *b == b'\\' && !escaped;
            match b {
                // The shell takes the next line for the rest of this one.
                b'\r' | b'\n' if escaped => {}
                // The end of a line, or the driver drops it (^U), or all that waits (^C, ^\, ^Z).
                b'\r' | b'\n' | 0x15 | 0x03 | 0x1c | 0x1a => self.half = false,
                // ^D is no text; nor is Ctrl-O, which macOS's driver takes.
                0x04 | &CTRL_O => {}
                _ if i >= ahead => self.half = true,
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
    fn startup_questions_are_kept_quiet_but_for_the_persons_own_values() {
        let all = quiet_start(|_| false);
        assert_eq!(all, [pair("DISABLE_AUTO_UPDATE", "true"), pair("POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD", "true")]);
        assert_eq!(quiet_start(|k| k == "DISABLE_AUTO_UPDATE"), [pair("POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD", "true")]);
        // That would update without asking.
        assert!(QUIET_START.iter().all(|(k, _)| *k != "DISABLE_UPDATE_PROMPT"));
    }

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
    fn with_env_sets_some_and_takes_the_others_away() {
        let l = launch(&v(&["zsh", "-l"]), Path::new("/h"), None, None).unwrap();
        let names = v(&["A", "B"]);
        let l = l.with_env(vec![pair("A", "1")], &names);
        assert!(l.set.contains(&pair("A", "1")) && l.set.iter().all(|(k, _)| k != "B"), "{l:?}");
        assert!(l.unset.contains(&"B".to_string()) && !l.unset.contains(&"A".to_string()), "{l:?}");
        assert!(l.unset.contains(&"RAPP_RESTORE_VENV".to_string()), "{l:?}");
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
    fn a_need_stays_until_the_next_run() {
        let need = format!("need;{}", STANDARD.encode("codex 用不了默认模型\u{7}"));
        assert_eq!(parse_report(need.as_bytes()), Some(Report::Need("codex 用不了默认模型".into())));
        assert_eq!(parse_report(b"need;"), None);
        assert_eq!(parse_report(format!("need;{}", STANDARD.encode(" ")).as_bytes()), None);
        let long = format!("need;{}", STANDARD.encode("字".repeat(NEED_MAX + 5)));
        assert!(matches!(parse_report(long.as_bytes()), Some(Report::Need(t)) if t.chars().count() == NEED_MAX));
        let mut s = ShellState::default();
        s.apply(Report::Run("codex".into()));
        s.apply(parse_report(need.as_bytes()).unwrap());
        s.prompt(true);
        assert_eq!(s.need.as_deref(), Some("codex 用不了默认模型"), "a prompt keeps it");
        s.apply(parse_report(b"state;cwd=L3Q=").unwrap());
        assert!(s.need.is_some(), "so does a state");
        s.apply(Report::Run("codex -m x".into()));
        assert_eq!(s.need, None);
    }

    #[test]
    fn run_clears_pending() {
        let mut s = ShellState { pending: Some("claude -c".into()), pending_resume: Some(Default::default()), ..Default::default() };
        s.apply(parse_report(b"state;cwd=L3Q=").unwrap());
        s.prompt(true);
        assert!(s.pending.is_some() && s.pending_resume.is_some());
        s.apply(Report::Run("ls".into()));
        assert_eq!((s.pending, s.pending_resume, s.running.as_deref()), (None, None, Some("ls")));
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
        s.typed(b"x", true, 99);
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
        s.typed(b"x", true, 99);
        s.prompt(false);
        assert!(!s.empty);
    }

    #[test]
    fn a_line_after_ctrl_o_is_not_empty_until_it_is_run() {
        let at_prompt = || ShellState { hooked: true, marked: true, empty: true, ..Default::default() };
        let mut s = at_prompt();
        s.typed(b"\x1b[A\x0f", true, 99);
        s.prompt(true);
        assert!(!s.empty);
        s.typed(b"\r", true, 99);
        s.prompt(true);
        assert!(s.empty);
        // Twice, and the second line asks something: that Enter is not for the line behind it.
        s.typed(b"\x0f\x0f", true, 99);
        s.prompt(true);
        s.typed(b"y\r", true, 99);
        s.prompt(true);
        assert!(!s.empty);
        s.typed(b"\x03", true, 99);
        s.prompt(true);
        assert!(s.empty);
        // The same with a program in front.
        s.typed(b"\x0f", true, 99);
        s.typed(b"y\r", false, 99);
        s.prompt(true);
        assert!(!s.empty);
        // Held down: the next one comes while what the first ran is in front. bash gets it all the same.
        let mut s = at_prompt();
        s.typed(b"\x0f", true, 99);
        s.typed(b"\x0f", false, 99);
        s.prompt(true);
        s.prompt(true);
        assert!(!s.empty);
        // In a program the key is the program's, whether the run was reported or not.
        let mut s = at_prompt();
        s.typed(b"claude\r", true, 99);
        s.typed(b"\x0f", false, 99);
        s.prompt(true);
        assert!(s.empty);
    }

    #[test]
    fn half_a_line_typed_ahead_fills_the_next_one() {
        // (what is typed while a command runs, whether the next line is empty)
        for (typed, empty) in [
            (&["x"][..], false),
            (&["x", "\r"], true),
            (&["x\r"], true),
            (&["x\ry"], false),
            (&["x\x03"], true),
            (&["x", "\x15"], true),
            (&["x", "\x1a"], true),
            // It goes on behind a backslash, unless that is one itself.
            (&["x\\\r"], false),
            (&["x\\", "\r"], false),
            (&["x\\\\\r"], true),
            (&["x\\y\r"], true),
            (&["x\\\r", "y\r"], true),
            (&["x\\\x15", "\r"], true),
            (&["x", "\x04"], false),
            (&["\x04"], true),
            // Not told from text that is still there.
            (&["x", "\x7f"], false),
        ] {
            let mut s = ShellState { hooked: true, marked: true, ..Default::default() };
            for t in typed {
                s.typed(t.as_bytes(), false, 0);
            }
            s.prompt(true);
            assert_eq!(s.empty, empty, "{typed:?}");
            // A whole line typed ahead is run first: the half one is in the line after it.
            s.prompt(true);
            assert_eq!(s.empty, empty, "{typed:?}");
            s.typed(b"\r", false, 99);
            s.prompt(true);
            assert!(s.empty, "{typed:?}");
        }
    }

    #[test]
    fn a_command_pre_typed_before_the_hooks_mark_fills_that_line() {
        let mut s = ShellState { hooked: true, ..Default::default() };
        s.prompt(false);
        s.pre_typed();
        s.prompt(true);
        assert!(!s.empty);
        s.typed(b"x", true, 99);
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
