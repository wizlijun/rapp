//! `rapp view <target> [--no-start] [--json] [--from <device>]` (rapp-view spec): has rApp's window on this computer show a
//! file in its reader or viewer, or a web address, and comes to the front for it. Shown only on this computer: there is no
//! `--on`. `--from` (rt-doc-open): the target is a path as the Host of that device wrote it, a file there, which comes here
//! first; only the owner's round-table window says it (it takes the owner's token). The exit codes and
//! the JSON are fixed (§5): other programs (the round table) write their words by them.

use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// What was asked.
#[derive(Debug, PartialEq)]
pub struct Ask {
    pub target: String,
    /// Open rApp when its window is not there (not with `--no-start`).
    pub start: bool,
    pub json: bool,
    /// The device whose Host said the target (`--from`).
    pub from: Option<String>,
}

/// How long the service has for a view when a window is there: its own wait for the answer, and more.
const CALL_WAIT: Duration = Duration::from_secs(25);
/// How long rApp has to be there once it was opened.
const WINDOW_WAIT: Duration = Duration::from_secs(30);

/// rApp's app on a Mac, for `open -b`.
#[cfg(target_os = "macos")]
const BUNDLE_ID: &str = "com.rapphub.rapp";

/// `rapp view <target> [--no-start] [--json] [--from <device>]`: flags in any order, each once; after `--` all is the target.
pub fn parse(rest: &[String]) -> Result<Ask, String> {
    let (mut target, mut start, mut json, mut flags, mut from) = (None::<String>, true, false, true, None::<String>);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--" if flags => flags = false,
            "--from" if flags && from.is_some() => return Err("写了两次：--from".into()),
            "--from" if flags => from = Some(it.next().filter(|d| !d.is_empty() && !d.starts_with('-')).ok_or("--from 后面要写设备")?.clone()),
            "--json" if flags && !json => json = true,
            "--no-start" if flags && start => start = false,
            "--json" | "--no-start" if flags => return Err(format!("写了两次：{a}")),
            "--on" if flags => return Err("rapp view 只在这台电脑上打开，没有 --on".into()),
            f if flags && f.starts_with('-') && f.len() > 1 => return Err(format!("不认识的选项：{f}")),
            t if target.is_none() => target = Some(t.to_string()),
            extra => return Err(format!("多写了：{extra}")),
        }
    }
    let target = target.filter(|t| !t.is_empty()).ok_or("要写文件路径或网址")?;
    Ok(Ask { target, start, json, from })
}

/// Whether `s` begins with a scheme (`https:`, `javascript:`), not a drive (`C:\`).
fn has_scheme(s: &str) -> bool {
    let Some((head, rest)) = s.split_once(':') else { return false };
    let mut chars = head.chars();
    let alpha = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    alpha && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) && !(head.len() == 1 && rest.starts_with(['\\', '/']))
}

/// `target` as the service takes it: a path that is not absolute is from `cwd`, where this runs, which the service does not
/// know. An address, `~/…` (the service has the home) and an absolute path go as they are.
pub fn resolve(target: &str, cwd: &Path) -> String {
    if has_scheme(target) || target.starts_with('~') || Path::new(target).is_absolute() {
        return target.to_string();
    }
    cwd.join(target).to_string_lossy().into_owned()
}

/// The exit code of a failure's `code` (§5).
pub fn exit_of(code: &str) -> i32 {
    match code {
        "usage" => 2,
        "not_running" => 3,
        "not_found" => 4,
        "unsupported" => 5,
        // What every rapp command ends with in a card marked 外部风险 (`ipc::risk_card`).
        "risk card" => 6,
        "denied" => 7,
        "no_window" => 8,
        "timeout" => 9,
        // A `rapp://` address of another device that could not be asked (rt-docs).
        "offline" => 10,
        _ => 1,
    }
}

/// Says a failure (stderr, or the JSON on stdout) and gives its exit code.
fn fail(json: bool, code: &str, message: &str, extra: Value) -> i32 {
    if json {
        let mut o = json!({"ok": false, "error": code, "message": message});
        if let (Some(m), Value::Object(e)) = (o.as_object_mut(), extra) {
            m.extend(e);
        }
        println!("{o}");
    } else {
        eprintln!("{message}");
    }
    exit_of(code)
}

/// The line for a person, of a view that went well.
fn done_line(r: &Value) -> String {
    let what = r["path"].as_str().or(r["url"].as_str()).unwrap_or("");
    let line = match (r["kind"].as_str(), r["shown"].as_str()) {
        (Some("url"), Some("system")) => format!("已在系统浏览器里打开：{what}"),
        (_, Some("system")) => format!("已交给这台电脑的默认程序打开：{what}"),
        _ => format!("已在 rApp 里打开：{what}"),
    };
    if r["locked"] == true {
        format!("{line}（rApp 锁着，解锁后就能看到）")
    } else {
        line
    }
}

/// The service's reply, as the command ends with it: the exit code.
pub fn finish(json: bool, r: &Value, started: bool) -> i32 {
    if r["ok"] == true {
        if json {
            let mut o = json!({"ok": true, "kind": r["kind"], "shown": r["shown"]});
            for k in ["path", "url", "addr"] {
                if r[k].is_string() {
                    o[k] = r[k].clone();
                }
            }
            if r["locked"] == true {
                o["locked"] = json!(true);
            }
            if started {
                o["started"] = json!(true);
            }
            println!("{o}");
        } else {
            println!("{}", done_line(r));
        }
        return 0;
    }
    if r["error"] == "unknown cmd" {
        return fail(json, "failed", "先升级本机的 rApp 服务", json!({}));
    }
    let code = r["code"].as_str().unwrap_or("failed");
    let message = r["error"].as_str().filter(|m| !m.is_empty()).unwrap_or("没有成功");
    let mut extra = json!({});
    if let Some(why) = r["why"].as_str() {
        extra["why"] = json!(why);
    }
    if started {
        extra["started"] = json!(true);
    }
    fail(json, code, message, extra)
}

/// Asks the service; its reply, or the code of why there is none.
async fn ask(cmd: Value, wait: Duration) -> Result<Value, &'static str> {
    match crate::ipc::call_why(&crate::ipc::local_dir(), cmd, wait).await {
        Ok(r) => Ok(r),
        Err(crate::ipc::Silence::NoOne) => Err("not_running"),
        Err(crate::ipc::Silence::Hung) => Err("timeout"),
    }
}

/// Opens rApp, as a person would; why not, in words.
fn start_app() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let s = std::process::Command::new("/usr/bin/open").args(["-b", BUNDLE_ID]).status().map_err(|e| e.to_string())?;
        if s.success() {
            Ok(())
        } else {
            Err("找不到 rApp，或者这里不能打开别的程序".into())
        }
    }
    #[cfg(windows)]
    {
        use std::process::Stdio;
        let own = std::env::current_exe().unwrap_or_default();
        let exe = crate::gui::gui_exe(&own, &|p| p.is_file(), &|p| std::fs::read_to_string(p).ok())
            .map_err(|p| format!("找不到 rApp 的界面程序（{}）", p.display()))?;
        std::process::Command::new(&exe)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("rApp 的界面程序没有启动（{e}）"))
    }
    #[cfg(target_os = "linux")]
    {
        use std::process::Stdio;
        let exe = linux_gui(&std::env::current_exe().unwrap_or_default());
        if !exe.is_file() {
            return Err(format!("找不到 rApp 的界面程序（{}）", exe.display()));
        }
        std::process::Command::new(&exe)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("rApp 的界面程序没有启动（{e}）"))
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        Err("这台电脑上要先自己打开 rApp".into())
    }
}

/// Linux: the GUI beside this program in its bundle (`/opt/rapp/rapp-gui` for `/opt/rapp/rapp-cli`, a portable bundle's).
#[cfg(any(target_os = "linux", test))]
fn linux_gui(own: &std::path::Path) -> std::path::PathBuf {
    own.parent().unwrap_or(std::path::Path::new("")).join("rapp-gui")
}

/// Hyprland: focuses rApp's main window, by the class the GTK runner gives it (its GApplication id,
/// gui/linux/CMakeLists.txt APPLICATION_ID). A Wayland window that presents itself is not let to the front.
#[cfg(any(target_os = "linux", test))]
const HYPR_FOCUS_RAPP: [&str; 3] = ["dispatch", "focuswindow", r"class:^(com\.rapp\.rapp)$"];

/// Brings rApp's main window to the front: on a Mac what opening it again does (a window asking for itself is not let to the
/// front by macOS). Elsewhere the window does it itself; on Windows it may, since [allow_front] said so.
fn front_app() {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/open").args(["-b", BUNDLE_ID]).status();
    }
    // Linux on Hyprland: the window shows itself, and Hyprland gives it the focus when asked (linux-parity #8).
    #[cfg(target_os = "linux")]
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        use std::process::Stdio;
        let _ = std::process::Command::new("hyprctl")
            .args(HYPR_FOCUS_RAPP)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Windows: lets rApp's window come to the front, which Windows lets only a program that is in front itself (this one,
/// when the person's program ran it).
fn allow_front() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
        AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Whether a view shown so is in rApp's window, which then comes to the front.
fn in_window(r: &Value) -> bool {
    r["ok"] == true && matches!(r["shown"].as_str(), Some("reader" | "viewer" | "browser"))
}

/// The request: with `from` the target as it was written (it is a path of that device, from its Host's directories) and the
/// owner's token, or why that cannot be had; else a relative path from `cwd`.
pub fn request(a: &Ask, cwd: &Path, local: &Path) -> Result<Value, String> {
    match &a.from {
        Some(from) => crate::ipc::with_owner_in(json!({"cmd": "view", "target": a.target, "from": from}), local)
            .map_err(|e| if e == crate::ipc::OWNER_ONLY_LINE { OWNER_VIEW_LINE.to_string() } else { e }),
        None => Ok(json!({"cmd": "view", "target": resolve(&a.target, cwd)})),
    }
}

/// `--from` without the owner's token (the service's words for it are the same).
pub const OWNER_VIEW_LINE: &str = "只有东家本人在圆桌窗口里点，才能打开 Host 说的文件";

pub async fn run(a: Ask) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_default();
    let cmd = match request(&a, &cwd, &crate::ipc::local_dir()) {
        Ok(c) => c,
        Err(line) => return fail(a.json, "denied", &line, json!({})),
    };
    allow_front();
    let mut r = match ask(cmd.clone(), CALL_WAIT).await {
        Ok(r) => r,
        Err(code) => return fail(a.json, code, if code == "timeout" { "rApp 服务没有回话" } else { "本机的 rApp 服务没有在运行" }, json!({})),
    };
    let mut started = false;
    if r["code"] == "no_window" && a.start {
        if let Err(why) = start_app() {
            return fail(a.json, "no_window", &format!("rApp 窗口没开，也没能打开它：{why}"), json!({}));
        }
        started = true;
        let mut again = cmd;
        again["wait_gui_ms"] = json!(WINDOW_WAIT.as_millis() as u64);
        r = match ask(again, CALL_WAIT + WINDOW_WAIT).await {
            Ok(r) => r,
            Err(code) => return fail(a.json, code, "rApp 服务没有回话", json!({"started": true})),
        };
    }
    if in_window(&r) && !started {
        front_app();
    }
    finish(a.json, &r, started)
}

#[cfg(test)]
mod tests {
    /// Linux (linux-parity #8): rApp not open, `rapp view` starts the GUI beside this program; open, Hyprland is asked to
    /// focus its window by the class the GTK runner gives it (its GApplication id), since a Wayland window asking for
    /// itself is not let to the front.
    #[test]
    fn on_linux_the_gui_beside_is_started_and_hyprland_focuses_it_by_its_class() {
        use std::path::Path;
        assert_eq!(super::linux_gui(Path::new("/opt/rapp/rapp-cli")), Path::new("/opt/rapp/rapp-gui"));
        assert_eq!(super::linux_gui(Path::new("/home/a/rapp 1/rapp-cli")), Path::new("/home/a/rapp 1/rapp-gui"));
        let cmake = include_str!("../../../gui/linux/CMakeLists.txt");
        let id = cmake.lines().find_map(|l| l.strip_prefix("set(APPLICATION_ID \"")).and_then(|r| r.strip_suffix("\")")).unwrap();
        assert_eq!(super::HYPR_FOCUS_RAPP[2], format!("class:^({})$", id.replace('.', "\\.")));
    }

    use super::*;

    fn p(s: &str) -> Result<Ask, String> {
        let v: Vec<String> = s.split_whitespace().map(String::from).collect();
        parse(&v)
    }

    fn ask(t: &str, start: bool, json: bool) -> Ask {
        Ask { target: t.into(), start, json, from: None }
    }

    #[test]
    fn arguments() {
        assert_eq!(p("a.md"), Ok(ask("a.md", true, false)));
        assert_eq!(p("--json https://x.y/z"), Ok(ask("https://x.y/z", true, true)));
        assert_eq!(p("/a.md --no-start --json"), Ok(ask("/a.md", false, true)));
        assert_eq!(p("-- --odd-name.md"), Ok(ask("--odd-name.md", true, false)));
        assert_eq!(p("-- --json"), Ok(ask("--json", true, false)));
        assert_eq!(p(""), Err("要写文件路径或网址".into()));
        assert_eq!(p("--json"), Err("要写文件路径或网址".into()));
        assert_eq!(p("a b"), Err("多写了：b".into()));
        assert_eq!(p("a --json --json"), Err("写了两次：--json".into()));
        assert_eq!(p("a --x"), Err("不认识的选项：--x".into()));
        assert_eq!(p("a --on mac"), Err("rapp view 只在这台电脑上打开，没有 --on".into()));
        assert_eq!(p("-"), Ok(ask("-", true, false)));
        // What a Host said on another device (rt-doc-open).
        let from = |t: &str, d: &str| Ask { from: Some(d.into()), ..ask(t, true, true) };
        assert_eq!(p("--from 123456789 --json docs/周报.md"), Ok(from("docs/周报.md", "123456789")));
        assert_eq!(p("--json docs/a.md --from mac2"), Ok(from("docs/a.md", "mac2")));
        assert_eq!(p("--from mac2 --json -- -odd.md"), Ok(from("-odd.md", "mac2")));
        assert_eq!(p("a.md --from"), Err("--from 后面要写设备".into()));
        assert_eq!(p("a.md --from --json"), Err("--from 后面要写设备".into()));
        assert_eq!(p("a.md --from x --from y"), Err("写了两次：--from".into()));
    }

    /// With `--from` the path is that device's, as its Host wrote it: not from where this runs; and the owner's token goes
    /// with it, or nothing is asked.
    #[test]
    fn from_another_device_takes_the_owners_token() {
        let t = tempfile::tempdir().unwrap();
        let cwd = if cfg!(windows) { Path::new(r"C:\w") } else { Path::new("/w") };
        let a = Ask { from: Some("123456789".into()), ..ask("docs/a.md", true, true) };
        assert_eq!(request(&a, cwd, t.path()), Err("先升级本机的 rApp 服务".into()));
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        assert_eq!(request(&a, cwd, t.path()), Err(OWNER_VIEW_LINE.into()));
        std::fs::write(t.path().join("owner.token"), "tok\n").unwrap();
        assert_eq!(request(&a, cwd, t.path()), Ok(json!({"cmd": "view", "target": "docs/a.md", "from": "123456789", "owner": "tok"})));
        let here = ask("docs/a.md", true, true);
        assert_eq!(request(&here, cwd, t.path()), Ok(json!({"cmd": "view", "target": cwd.join("docs/a.md").to_string_lossy()})));
    }

    #[test]
    fn relative_paths_are_from_where_it_runs() {
        let (cwd, abs) = if cfg!(windows) { (Path::new(r"C:\w\d"), r"C:\x\a.md") } else { (Path::new("/w/d"), "/x/a.md") };
        assert_eq!(resolve("a.md", cwd), cwd.join("a.md").to_string_lossy());
        assert_eq!(resolve("../b/a.md", cwd), cwd.join("../b/a.md").to_string_lossy());
        for same in [abs, "~/a.md", "~", "https://a/b", "file:///x", "javascript:alert(1)", "rapp-copy:x", "rapp://123456789/term:pty:1798438389T00/w/a.md"] {
            assert_eq!(resolve(same, cwd), same, "{same}");
        }
    }

    #[test]
    fn exit_codes_are_fixed() {
        for (code, n) in [
            ("usage", 2),
            ("not_running", 3),
            ("not_found", 4),
            ("unsupported", 5),
            ("risk card", 6),
            ("denied", 7),
            ("no_window", 8),
            ("timeout", 9),
            ("offline", 10),
            ("failed", 1),
            ("anything else", 1),
        ] {
            assert_eq!(exit_of(code), n, "{code}");
        }
    }

    #[test]
    fn replies_end_the_command() {
        let ok = json!({"ok": true, "kind": "file", "path": "/a.md", "shown": "reader"});
        assert_eq!(finish(true, &ok, false), 0);
        assert_eq!(done_line(&ok), "已在 rApp 里打开：/a.md");
        let url = json!({"ok": true, "kind": "url", "url": "https://a/", "shown": "system"});
        assert_eq!(done_line(&url), "已在系统浏览器里打开：https://a/");
        let sys = json!({"ok": true, "kind": "file", "path": "/a.pdf", "shown": "system"});
        assert_eq!(done_line(&sys), "已交给这台电脑的默认程序打开：/a.pdf");
        let locked = json!({"ok": true, "kind": "file", "path": "/a.md", "shown": "reader", "locked": true});
        assert_eq!(done_line(&locked), "已在 rApp 里打开：/a.md（rApp 锁着，解锁后就能看到）");
        for (code, n) in [("not_found", 4), ("unsupported", 5), ("denied", 7), ("no_window", 8), ("timeout", 9), ("usage", 2), ("failed", 1)] {
            assert_eq!(finish(true, &json!({"ok": false, "code": code, "error": "x"}), false), n, "{code}");
        }
        assert_eq!(finish(true, &json!({"ok": false, "error": "unknown cmd"}), false), 1);
        assert_eq!(finish(true, &json!({"ok": false}), false), 1);
    }

    #[test]
    fn only_what_shows_in_the_window_brings_it_forward() {
        assert!(in_window(&json!({"ok": true, "shown": "reader"})));
        assert!(in_window(&json!({"ok": true, "shown": "viewer"})));
        assert!(!in_window(&json!({"ok": true, "shown": "system"})));
        assert!(!in_window(&json!({"ok": false, "shown": "reader"})));
    }

    #[test]
    fn usage_names_it() {
        assert!(crate::args::USAGE.contains("\nrapp view <文件或网址> [--no-start] [--json] [--from <设备>]"));
    }
}
