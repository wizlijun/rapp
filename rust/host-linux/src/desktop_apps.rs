//! Linux desktop application discovery (`list-installed`), default-app file opening (`open-file`),
//! and `desktop-app:<desktop-id>` resolution/launching for `rapp-host`.

// Most of this file only builds on Linux; on the Mac gate the helpers it uses would read as unused.
#![cfg_attr(not(target_os = "linux"), allow(unused_imports, dead_code))]

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Prefix for installed XDG `.desktop` applications advertised by `list-installed`.
pub const DESKTOP_APP_PREFIX: &str = "desktop-app:";

/// How long `open-file` waits for the launcher command before giving up (matches macOS/Windows).
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);

/// How long `open-file` waits for the opened application window to appear so it can return `linux:<pid>:<start>`.
const OPEN_WINDOW_WAIT: Duration = Duration::from_secs(4);

/// How long `serve --app desktop-app:<id>` waits for a newly launched app's window to appear.
const LAUNCH_WINDOW_WAIT: Duration = Duration::from_secs(10);

/// Executables / desktop stems that run, install, script, or unpack what they open (all lowercase).
const RUNNERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "csh",
    "ksh",
    "ghostty",
    "com.mitchellh.ghostty",
    "alacritty",
    "kitty",
    "foot",
    "wezterm",
    "org.wezfurlong.wezterm",
    "xterm",
    "uxterm",
    "konsole",
    "org.kde.konsole",
    "gnome-terminal",
    "org.gnome.terminal",
    "xfce4-terminal",
    "tilix",
    "terminator",
    "urxvt",
    "st",
    "python",
    "python2",
    "python3",
    "node",
    "nodejs",
    "perl",
    "ruby",
    "java",
    "javaw",
    "wine",
    "wine64",
    "file-roller",
    "org.gnome.fileroller",
    "ark",
    "org.kde.ark",
    "engrampa",
    "xarchiver",
    "pacman",
    "pamac-manager",
    "flatpak",
    "snap",
    "pkexec",
    "sudo",
    "su",
    "xdg-open",
    "gio",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntry {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub exec_bin: String,
    pub wm_class: Option<String>,
    pub terminal: bool,
    pub hidden: bool,
    pub no_display: bool,
}

impl DesktopEntry {
    pub fn app_id(&self) -> String {
        format!("{DESKTOP_APP_PREFIX}{}", self.id)
    }

    /// Lowercased tokens that identify a running window belonging to this `.desktop` entry.
    pub fn match_tokens(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(c) = &self.wm_class {
            let t = c.trim().to_ascii_lowercase();
            if !t.is_empty() {
                out.push(t);
            }
        }
        if !self.exec_bin.is_empty() {
            let t = self.exec_bin.to_ascii_lowercase();
            if !out.contains(&t) {
                out.push(t);
            }
        }
        let stem = self.id.strip_suffix(".desktop").unwrap_or(&self.id).to_ascii_lowercase();
        if !stem.is_empty() && !out.contains(&stem) {
            out.push(stem.clone());
        }
        if let Some((_, last)) = stem.rsplit_once('.') {
            if !last.is_empty() && !out.contains(&last.to_string()) {
                out.push(last.to_string());
            }
        }
        out
    }
}

/// Validates a `.desktop` identifier so it cannot escape directories or inject control chars.
pub fn valid_desktop_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 255
        && id.ends_with(".desktop")
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && !id.chars().any(|c| c.is_control())
}

/// Extracts the primary executable basename from a `.desktop` `Exec=` line, skipping `env` and `KEY=VAL` prefixes.
pub fn exec_basename(exec: &str) -> String {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escape = false;
    for ch in exec.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) if ch == '\\' => escape = true,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '\\' => escape = true,
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    let mut i = 0;
    while i < tokens.len() {
        let base = Path::new(&tokens[i])
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&tokens[i]);
        if base == "env" {
            i += 1;
            while i < tokens.len() {
                let t = tokens[i].as_str();
                if matches!(t, "-u" | "--unset" | "-C" | "--chdir" | "-S" | "--split-string") {
                    i += 2;
                } else if t.starts_with('-') || t.contains('=') {
                    i += 1;
                } else {
                    break;
                }
            }
            continue;
        }
        if tokens[i].contains('=') && !tokens[i].starts_with('/') {
            i += 1;
            continue;
        }
        return base.to_string();
    }
    String::new()
}

/// Parses the `[Desktop Entry]` group of a `.desktop` file.
pub fn parse_desktop_entry(id: &str, path: PathBuf, content: &str) -> Option<DesktopEntry> {
    let mut in_main = false;
    let mut kind = None;
    let mut name = None;
    let mut exec = None;
    let mut wm_class = None;
    let mut terminal = false;
    let mut hidden = false;
    let mut no_display = false;

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if in_main {
                break;
            }
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Type" => kind = Some(v),
            "Name" if name.is_none() => name = Some(v.to_string()),
            "Exec" if exec.is_none() => exec = Some(v.to_string()),
            "StartupWMClass" if wm_class.is_none() => wm_class = Some(v.to_string()),
            "Terminal" => terminal = v.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = v.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if kind != Some("Application") {
        return None;
    }
    let name = name?.trim().to_string();
    let exec = exec?;
    let exec_bin = exec_basename(&exec);
    if name.is_empty() || exec_bin.is_empty() {
        return None;
    }
    Some(DesktopEntry {
        id: id.to_string(),
        path,
        name,
        exec_bin,
        wm_class,
        terminal,
        hidden,
        no_display,
    })
}

/// Whether `open-file` refuses to open a file whose default handler is `entry`.
pub fn runs_what_it_opens(entry: &DesktopEntry) -> bool {
    if entry.terminal {
        return true;
    }
    let bin = entry.exec_bin.to_ascii_lowercase();
    let stem = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id).to_ascii_lowercase();
    let tail = stem.rsplit_once('.').map(|(_, t)| t).unwrap_or(&stem);
    RUNNERS.contains(&bin.as_str()) || RUNNERS.contains(&stem.as_str()) || RUNNERS.contains(&tail)
}

/// Standard XDG application directories in priority order.
pub fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(data_home).join("applications"));
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for part in data_dirs.split(':').filter(|s| !s.is_empty()) {
        let p = PathBuf::from(part).join("applications");
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}

fn collect_desktop_files(root: &Path, rel: &Path, depth: usize, out: &mut HashMap<String, PathBuf>) {
    if depth > 2 {
        return;
    }
    let Ok(rd) = fs::read_dir(root.join(rel)) else {
        return;
    };
    for ent in rd.flatten() {
        let path = ent.path();
        let Ok(ft) = ent.file_type() else { continue };
        let next_rel = rel.join(ent.file_name());
        if ft.is_dir() {
            collect_desktop_files(root, &next_rel, depth + 1, out);
        } else if (ft.is_file() || ft.is_symlink())
            && path.extension().and_then(|s| s.to_str()) == Some("desktop")
        {
            let id = next_rel.to_string_lossy().replace('/', "-");
            if valid_desktop_id(&id) {
                out.entry(id).or_insert(path);
            }
        }
    }
}

fn is_self_app(entry: &DesktopEntry) -> bool {
    let id = entry.id.to_ascii_lowercase();
    let bin = entry.exec_bin.to_ascii_lowercase();
    id == "rapp.desktop"
        || id == "rapp-omarchy.desktop"
        || id == "com.rapphub.rapp.desktop"
        || bin == "rapp"
        || bin == "rapp-gui"
}

/// Scans `dirs` for visible GUI `.desktop` applications, deduplicated by desktop ID and sorted by name.
pub fn scan_installed_in(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut by_id = HashMap::new();
    for dir in dirs {
        collect_desktop_files(dir, Path::new(""), 0, &mut by_id);
    }
    let mut entries = Vec::new();
    for (id, path) in by_id {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Some(entry) = parse_desktop_entry(&id, path, &text) else {
            continue;
        };
        if entry.hidden || entry.no_display || entry.terminal || is_self_app(&entry) {
            continue;
        }
        entries.push(entry);
    }
    entries.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    entries
}

/// Finds a specific `.desktop` entry by ID (including `NoDisplay` handlers that open files via MIME).
pub fn find_entry_in(dirs: &[PathBuf], id: &str) -> Option<DesktopEntry> {
    if !valid_desktop_id(id) {
        return None;
    }
    let mut by_id = HashMap::new();
    for dir in dirs {
        let direct = dir.join(id);
        if direct.is_file() {
            let text = fs::read_to_string(&direct).ok()?;
            return parse_desktop_entry(id, direct, &text);
        }
        collect_desktop_files(dir, Path::new(""), 0, &mut by_id);
    }
    let path = by_id.remove(id)?;
    let text = fs::read_to_string(&path).ok()?;
    parse_desktop_entry(id, path, &text)
}

/// JSON list for `rapp-host list-installed --json`.
pub fn list_installed_json() -> Value {
    let apps: Vec<Value> = scan_installed_in(&application_dirs())
        .into_iter()
        .map(|e| json!({"app": e.app_id(), "name": e.name}))
        .collect();
    json!({"apps": apps})
}

#[cfg(target_os = "linux")]
fn run_bounded(bin: &str, args: &[&std::ffi::OsStr], timeout: Duration) -> Result<String> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot start {bin}"))?;
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                bail!("{bin} failed");
            }
            let out = child.wait_with_output()?;
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("{bin} timed out");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Parses `standard::content-type: ...` from `gio info -a standard::content-type`.
pub fn parse_gio_mime_info(out: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let (_, v) = l.trim().split_once("standard::content-type:")?;
        let v = v.trim();
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// Parses `Default application for ...: foo.desktop` from `gio mime <mime>`.
pub fn parse_gio_default_app(out: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let l = l.trim();
        if !l.starts_with("Default application for") {
            return None;
        }
        let (_, v) = l.split_once(':')?;
        let id = v.trim();
        valid_desktop_id(id).then(|| id.to_string())
    })
}

#[cfg(target_os = "linux")]
fn query_mime_type(path: &Path) -> Option<String> {
    let o = std::ffi::OsStr::new;
    if let Ok(out) = run_bounded("gio", &[o("info"), o("-a"), o("standard::content-type"), path.as_os_str()], Duration::from_secs(5)) {
        if let Some(m) = parse_gio_mime_info(&out) {
            return Some(m);
        }
    }
    if let Ok(out) = run_bounded("xdg-mime", &[o("query"), o("filetype"), path.as_os_str()], Duration::from_secs(5)) {
        let m = out.trim();
        if !m.is_empty() {
            return Some(m.to_string());
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn query_default_desktop(mime: &str) -> Option<String> {
    let o = std::ffi::OsStr::new;
    if let Ok(out) = run_bounded("xdg-mime", &[o("query"), o("default"), o(mime)], Duration::from_secs(5)) {
        let id = out.trim();
        if valid_desktop_id(id) {
            return Some(id.to_string());
        }
    }
    if let Ok(out) = run_bounded("gio", &[o("mime"), o(mime)], Duration::from_secs(5)) {
        if let Some(id) = parse_gio_default_app(&out) {
            return Some(id);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn pid_matches_entry(pid: u32, name: &str, tokens: &[String]) -> bool {
    let lower_name = name.to_ascii_lowercase();
    if tokens.iter().any(|t| lower_name == *t || lower_name.contains(t)) {
        return true;
    }
    if let Ok(exe) = fs::read_link(format!("/proc/{pid}/exe")) {
        if let Some(base) = exe.file_name().and_then(|s| s.to_str()) {
            let b = base.to_ascii_lowercase();
            if tokens.contains(&b) {
                return true;
            }
        }
    }
    if let Ok(comm) = fs::read_to_string(format!("/proc/{pid}/comm")) {
        let c = comm.trim().to_ascii_lowercase();
        if tokens.contains(&c) {
            return true;
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn find_running_app(desktop: &crate::desktop::Desktop, entry: &DesktopEntry, existing_pids: Option<&HashSet<u32>>) -> Option<String> {
    let apps = desktop.applications().ok()?;
    let tokens = entry.match_tokens();
    for item in &apps {
        let (Some(app), Some(name), Some(pid)) = (
            item["app"].as_str(),
            item["name"].as_str(),
            item["pid"].as_u64().and_then(|p| u32::try_from(p).ok()),
        ) else {
            continue;
        };
        if pid_matches_entry(pid, name, &tokens) {
            return Some(app.to_string());
        }
    }
    if let Some(before) = existing_pids {
        for item in &apps {
            let (Some(app), Some(pid)) = (
                item["app"].as_str(),
                item["pid"].as_u64().and_then(|p| u32::try_from(p).ok()),
            ) else {
                continue;
            };
            if !before.contains(&pid) {
                return Some(app.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn running_pids(desktop: &crate::desktop::Desktop) -> HashSet<u32> {
    desktop
        .applications()
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|v| v["pid"].as_u64().and_then(|p| u32::try_from(p).ok()))
        .collect()
}

#[cfg(target_os = "linux")]
fn spawn_desktop_entry(entry: &DesktopEntry) -> Result<()> {
    let try_gio = Command::new("gio")
        .arg("launch")
        .arg(&entry.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if try_gio.is_ok() {
        return Ok(());
    }
    Command::new("gtk-launch")
        .arg(&entry.id)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot launch desktop application")?;
    Ok(())
}

/// Resolves `app` for `serve --app`: passes `desktop:` and `linux:<pid>:<start>` straight through,
/// and resolves or launches `desktop-app:<id>` into a live `linux:<pid>:<start>`.
#[cfg(target_os = "linux")]
pub fn resolve_or_launch(desktop: &crate::desktop::Desktop, app: &str) -> Result<String> {
    let Some(id) = app.strip_prefix(DESKTOP_APP_PREFIX) else {
        return Ok(app.to_string());
    };
    let entry = find_entry_in(&application_dirs(), id).context("installed application not found")?;
    if entry.hidden || entry.terminal || is_self_app(&entry) {
        bail!("application cannot be launched");
    }
    if let Some(live) = find_running_app(desktop, &entry, None) {
        return Ok(live);
    }
    let before = running_pids(desktop);
    spawn_desktop_entry(&entry)?;
    let deadline = Instant::now() + LAUNCH_WINDOW_WAIT;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        if let Some(live) = find_running_app(desktop, &entry, Some(&before)) {
            return Ok(live);
        }
    }
    bail!("application window did not appear")
}

/// Opens `path` with the default desktop application for its MIME type.
/// Returns `(app_id, display_name)` or a short error code (`"no app"`, `"runnable"`, `"failed"`) without echoing `path`.
#[cfg(target_os = "linux")]
pub fn open_file(path: &str) -> std::result::Result<(String, String), &'static str> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err("failed");
    }
    let mime = query_mime_type(p).ok_or("no app")?;
    let desktop_id = query_default_desktop(&mime).ok_or("no app")?;
    let entry = find_entry_in(&application_dirs(), &desktop_id).ok_or("no app")?;
    if runs_what_it_opens(&entry) {
        return Err("runnable");
    }
    let desktop = crate::desktop::Desktop::connect().ok();
    let before = desktop.as_ref().map(running_pids);

    let o = std::ffi::OsStr::new;
    let launched = run_bounded("gio", &[o("open"), p.as_os_str()], OPEN_TIMEOUT)
        .or_else(|_| run_bounded("xdg-open", &[p.as_os_str()], OPEN_TIMEOUT));
    if launched.is_err() {
        return Err("failed");
    }

    if let Some(d) = desktop.as_ref() {
        let deadline = Instant::now() + OPEN_WINDOW_WAIT;
        while Instant::now() < deadline {
            if let Some(live) = find_running_app(d, &entry, before.as_ref()) {
                return Ok((live, entry.name));
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    Ok((entry.app_id(), entry.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entries_and_filters_hidden_or_terminal() {
        let t = tempfile::tempdir().unwrap();
        let d1 = t.path().join("user");
        let d2 = t.path().join("sys");
        fs::create_dir_all(&d1).unwrap();
        fs::create_dir_all(&d2).unwrap();

        fs::write(
            d2.join("firefox.desktop"),
            "[Desktop Entry]\nType=Application\nName=Firefox\nExec=/usr/lib/firefox/firefox %u\nStartupWMClass=firefox\n\n[Desktop Action new-window]\nName=New Window\nExec=firefox --new-window\n",
        )
        .unwrap();
        // User override with same ID wins.
        fs::write(
            d1.join("firefox.desktop"),
            "[Desktop Entry]\nType=Application\nName=Firefox Nightly\nExec=env MOZ_ENABLE_WAYLAND=1 /opt/firefox/firefox-bin %u\n",
        )
        .unwrap();
        fs::write(
            d2.join("hidden.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden\nExec=foo\nNoDisplay=true\n",
        )
        .unwrap();
        fs::write(
            d2.join("htop.desktop"),
            "[Desktop Entry]\nType=Application\nName=Htop\nExec=htop\nTerminal=true\n",
        )
        .unwrap();
        fs::write(
            d2.join("rapp.desktop"),
            "[Desktop Entry]\nType=Application\nName=rApp\nExec=/opt/rapp/rapp\n",
        )
        .unwrap();

        let apps = scan_installed_in(&[d1, d2]);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].id, "firefox.desktop");
        assert_eq!(apps[0].app_id(), "desktop-app:firefox.desktop");
        assert_eq!(apps[0].name, "Firefox Nightly");
        assert_eq!(apps[0].exec_bin, "firefox-bin");
    }

    #[test]
    fn exec_basename_strips_env_and_quotes() {
        assert_eq!(exec_basename("env FOO=1 BAR=2 \"/usr/bin/evince\" %U"), "evince");
        assert_eq!(exec_basename("FOO=bar /usr/bin/gimp-2.10 %F"), "gimp-2.10");
        assert_eq!(exec_basename("env -u WAYLAND_DISPLAY /usr/bin/code %F"), "code");
    }

    #[test]
    fn runners_and_terminals_are_blocked_by_open_file() {
        let mk = |id: &str, bin: &str, term: bool| DesktopEntry {
            id: id.into(),
            path: PathBuf::from("/tmp/x.desktop"),
            name: "X".into(),
            exec_bin: bin.into(),
            wm_class: None,
            terminal: term,
            hidden: false,
            no_display: false,
        };
        assert!(runs_what_it_opens(&mk("com.mitchellh.ghostty.desktop", "ghostty", false)));
        assert!(runs_what_it_opens(&mk("org.gnome.FileRoller.desktop", "file-roller", false)));
        assert!(runs_what_it_opens(&mk("custom.desktop", "vim", true)));
        assert!(!runs_what_it_opens(&mk("org.gnome.Evince.desktop", "evince", false)));
    }

    #[test]
    fn desktop_id_validation_rejects_traversal() {
        assert!(valid_desktop_id("org.gnome.Evince.desktop"));
        assert!(!valid_desktop_id("../evil.desktop"));
        assert!(!valid_desktop_id("a/b.desktop"));
        assert!(!valid_desktop_id("not-desktop"));
        assert!(!valid_desktop_id(""));
    }

    #[test]
    fn gio_output_parsers_extract_mime_and_default_handler() {
        assert_eq!(
            parse_gio_mime_info("attributes:\n  standard::content-type: application/pdf\n"),
            Some("application/pdf".into())
        );
        assert_eq!(
            parse_gio_default_app(
                "Default application for “application/pdf”: org.gnome.Evince.desktop\nRegistered applications:\n"
            ),
            Some("org.gnome.Evince.desktop".into())
        );
        assert_eq!(parse_gio_default_app("No default applications for 'application/x-unknown'\n"), None);
    }
}
