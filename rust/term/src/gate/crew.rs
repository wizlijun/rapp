//! The sandbox a crew starts in (SF-261213-31 ③, second round): a Claude Code the Host starts in a terminal of
//! `rapp term` is kept off rApp's `local/` as the Host is (exec-permission spec §4.12), and then it starts as any open
//! command does. [`settings`] is what rApp writes for it (`local/crew-sandbox.json`); [`sandboxed`] tells a line that
//! starts Claude Code in it from one that does not. What is not told for sure is not in it.
//!
//! Claude Code's own rules this leans on (2.1.358, tried 2026-12-24): `--settings` comes before the project's and the
//! user's settings, lists are added together; `disableAllHooks` there stops the project's hooks too (they run outside
//! the sandbox); writes are let only in the directory it starts in and what `allowWrite` lists, never into that
//! directory's `.claude/`, `.mcp.json`, `.git/hooks`, `.git/config`, nor `~/.claude` or the shell's start files;
//! the narrower `allowRead` lets `ipc.token` through `denyRead`; a denied write stays denied under `allowWrite`.

use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use super::split::{lex, prog_name};
use super::{Disk, Real};

/// The file rApp writes in its `local/`, for `claude --settings`.
pub const FILE: &str = "crew-sandbox.json";

/// Flags of Claude Code that start programs outside its sandbox, or let it write where the sandbox would not.
const OUTSIDE: [&str; 4] = ["--mcp-config", "--plugin-dir", "--add-dir", "--agents"];

/// Settings of a project (its `.claude/settings*.json`) that undo the sandbox, run a program outside it, or start the
/// project's MCP servers unasked.
const UNDOING: [&str; 7] =
    ["sandbox", "apiKeyHelper", "awsAuthRefresh", "awsCredentialExport", "otelHeadersHelper", "enableAllProjectMcpServers", "enabledMcpjsonServers"];

/// Where a crew's builds may write besides its directory: the temporary places and the caches of the usual tools.
const WRITE: [&str; 17] = [
    "/tmp",
    "/private/tmp",
    "/private/var/folders",
    "~/.cargo/registry",
    "~/.cargo/git",
    "~/.cargo/.package-cache",
    "~/.cargo/.package-cache-mutate",
    "~/.cargo/.global-cache",
    "~/.pub-cache",
    "~/.gradle/caches",
    "~/.npm",
    "~/Library/Caches",
    "~/development/flutter/bin/cache",
    "~/flutter/bin/cache",
    "~/.flutter",
    "~/.dart-tool",
    "~/.dartServer",
];

/// Linux's place for the usual tools' caches (XDG), besides [`WRITE`].
const WRITE_LINUX: [&str; 1] = ["~/.cache"];

/// The places of [`WRITE`], and on `linux` those of [`WRITE_LINUX`] too.
fn writes(linux: bool) -> impl Iterator<Item = &'static str> {
    let more: &[&'static str] = if linux { &WRITE_LINUX } else { &[] };
    WRITE.iter().chain(more).copied()
}

/// Where its tests' own sockets are made.
const SOCKETS: [&str; 3] = ["/tmp", "/private/tmp", "/private/var/folders"];

fn real(p: &Path) -> PathBuf {
    Disk.real(p).unwrap_or_else(|| p.to_path_buf())
}

/// `p` as Claude Code takes a path of its settings: `~` is the home; else only a whole path.
fn whole(p: &str, home: &Path) -> Option<PathBuf> {
    let p = p.trim_end_matches('/');
    let p = if p.is_empty() { "/" } else { p };
    let at = if p == "~" {
        home.to_path_buf()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home.join(rest)
    } else if p.starts_with('/') {
        PathBuf::from(p)
    } else {
        return None;
    };
    // `..` is not followed: nothing of it is taken.
    if at.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return None;
    }
    Some(at)
}

fn inside(p: &Path, base: &Path) -> bool {
    p.starts_with(base) || real(p).starts_with(real(base))
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || real(a) == real(b)
}

/// Whether `p` is in the data root or holds it.
fn touches(p: &Path, root: &Path) -> bool {
    inside(p, root) || inside(root, p)
}

/// A crew's reports: `<data root>/agent/<id>/crew`, and what is in it.
fn in_crew_dir(p: &Path, root: &Path) -> bool {
    let rel = real(p);
    let Ok(rel) = rel.strip_prefix(real(root)) else { return false };
    let c: Vec<_> = rel.components().collect();
    c.len() >= 3 && c[0].as_os_str() == "agent" && matches!(c[1], Component::Normal(_)) && c[2].as_os_str() == "crew"
}

fn rule(verb: &str, p: &Path) -> String {
    format!("{verb}(/{}/**)", p.display())
}

/// The settings a crew starts with: `locals` (rApp's `local/`, the service's and the data root's) neither read nor
/// written, but each one's `ipc.token` read and `ipc.sock` reached, as the Host's (exec-permission spec §4.12); no hooks;
/// nothing run outside the sandbox. It may write the temporary places, the usual tools' caches and the Host's `crew/`
/// reports, and reach the network, as a crew's work needs. Nothing listed holds or is in `root`, the data root, but those
/// reports.
pub fn settings(locals: &[PathBuf], root: &Path, home: &Path) -> Value {
    let mut ls: Vec<PathBuf> = Vec::new();
    for l in locals {
        for p in [l.clone(), real(l)] {
            if !ls.contains(&p) {
                ls.push(p);
            }
        }
    }
    let path = |p: &Path| json!(p.display().to_string());
    let mut deny: Vec<Value> = Vec::new();
    for l in &ls {
        deny.push(json!(rule("Read", l)));
        deny.push(json!(rule("Edit", l)));
    }
    deny.push(json!(format!("Edit(/{}/agent/*/.claude/**)", root.display())));
    deny.push(json!("Edit(~/.claude/settings.json)"));
    deny.push(json!("Edit(~/.claude/settings.local.json)"));
    let keep = |p: &str| whole(p, home).is_some_and(|p| !touches(&p, root));
    let mut write: Vec<Value> = writes(cfg!(target_os = "linux")).filter(|p| keep(p)).map(|p| json!(p)).collect();
    if let Ok(agents) = std::fs::read_dir(root.join("agent")) {
        let mut ids: Vec<PathBuf> = agents.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        ids.sort();
        write.extend(ids.iter().map(|d| path(&d.join("crew"))));
    }
    let mut sockets: Vec<Value> = ls.iter().map(|l| path(&l.join("ipc.sock"))).collect();
    sockets.extend(SOCKETS.iter().filter(|p| keep(p)).map(|p| json!(p)));
    json!({
        "disableAllHooks": true,
        "permissions": {"deny": deny},
        "sandbox": {
            "enabled": true,
            "allowUnsandboxedCommands": false,
            "failIfUnavailable": true,
            "filesystem": {
                "denyRead": ls.iter().map(|l| path(l)).collect::<Vec<_>>(),
                "denyWrite": ls.iter().map(|l| path(l)).collect::<Vec<_>>(),
                "allowRead": ls.iter().map(|l| path(&l.join("ipc.token"))).collect::<Vec<_>>(),
                "allowWrite": write,
            },
            "network": {"allowedDomains": ["*"], "allowLocalBinding": true, "allowUnixSockets": sockets},
        },
    })
}

fn only(v: &Value, keys: &[&str]) -> Option<()> {
    v.as_object()?.keys().all(|k| keys.contains(&k.as_str())).then_some(())
}

fn strs(v: &Value) -> Option<Vec<&str>> {
    match v {
        Value::Null => Some(vec![]),
        Value::Array(a) => a.iter().map(Value::as_str).collect(),
        _ => None,
    }
}

/// Whether `s` keeps a Claude Code that starts with it off `<root>/local`: what [`settings`] gives, more places to write
/// or reach that neither hold nor are in the data root (but the `crew/` reports), and nothing that takes from it.
pub fn keeps_out(s: &Value, root: &Path, home: &Path) -> bool {
    check(s, root, home).is_some()
}

fn check(s: &Value, root: &Path, home: &Path) -> Option<()> {
    let local = root.join("local");
    only(s, &["disableAllHooks", "permissions", "sandbox"])?;
    (s["disableAllHooks"] == true).then_some(())?;
    let sb = &s["sandbox"];
    only(sb, &["enabled", "allowUnsandboxedCommands", "failIfUnavailable", "autoAllowBashIfSandboxed", "filesystem", "network"])?;
    (sb["enabled"] == true && sb["allowUnsandboxedCommands"] == false).then_some(())?;
    let fs = &sb["filesystem"];
    only(fs, &["denyRead", "denyWrite", "allowRead", "allowWrite"])?;
    let paths = |v: &Value| -> Option<Vec<PathBuf>> { strs(v)?.into_iter().map(|p| whole(p, home)).collect() };
    for key in ["denyRead", "denyWrite"] {
        paths(&fs[key])?.iter().any(|p| same(p, &local)).then_some(())?;
    }
    let token = local.join("ipc.token");
    paths(&fs["allowRead"])?.iter().all(|p| !touches(p, root) || same(p, &token)).then_some(())?;
    paths(&fs["allowWrite"])?.iter().all(|p| !touches(p, root) || in_crew_dir(p, root)).then_some(())?;
    let net = &sb["network"];
    if !net.is_null() {
        only(net, &["allowedDomains", "allowLocalBinding", "allowUnixSockets", "httpProxyPort", "socksProxyPort"])?;
        let sock = local.join("ipc.sock");
        paths(&net["allowUnixSockets"])?.iter().all(|p| !touches(p, root) || same(p, &sock)).then_some(())?;
    }
    let perm = &s["permissions"];
    only(perm, &["allow", "deny", "ask", "defaultMode"])?;
    let deny = strs(&perm["deny"])?;
    let has = |want: &[String]| want.iter().any(|w| deny.contains(&w.as_str()));
    let forms = |verb: &str| [rule(verb, &local), rule(verb, &real(&local))];
    (has(&forms("Read")) && has(&forms("Edit"))).then_some(())?;
    let agents = [format!("Edit(/{}/agent/*/.claude/**)", root.display()), format!("Edit(/{}/agent/*/.claude/**)", real(root).display())];
    has(&agents).then_some(())
}

/// A project's settings at `dir` that leave the sandbox as it is (none there is such).
fn project_keeps(dir: &Path) -> bool {
    for f in [".claude/settings.json", ".claude/settings.local.json"] {
        let Ok(t) = std::fs::read_to_string(dir.join(f)) else {
            if dir.join(f).exists() {
                return false;
            }
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&t) else { return false };
        let Some(o) = v.as_object() else { return false };
        if UNDOING.iter().any(|k| o.contains_key(*k)) || o.get("permissions").is_some_and(|p| p.get("additionalDirectories").is_some()) {
            return false;
        }
    }
    true
}

/// Whether `line`, run in `cwd`, starts Claude Code in a sandbox that keeps it off `<root>/local`: one command,
/// `claude` and its flags, one `--settings` that [`keeps_out`] (written in the line, or a file in `<root>/local`, which
/// neither the Host nor a crew can write), none of [`OUTSIDE`]; `cwd` neither in the data root nor holding it, and no
/// project settings there or above it that undo it, nor a `.mcp.json` there. Never on Windows: Claude Code has no
/// sandbox there.
pub fn sandboxed(line: &str, cwd: &Path, root: &Path, home: &Path) -> bool {
    if cfg!(windows) {
        return false;
    }
    let l = lex(line);
    let [cmd] = &l.cmds[..] else { return false };
    if l.opaque || cmd.first().map(|p| prog_name(p)) != Some("claude") {
        return false;
    }
    let mut given: Vec<&str> = Vec::new();
    let mut args = cmd[1..].iter();
    while let Some(a) = args.next() {
        if OUTSIDE.iter().any(|o| a == o || a.starts_with(&format!("{o}="))) {
            return false;
        }
        if a == "--settings" {
            let Some(v) = args.next() else { return false };
            given.push(v);
        } else if let Some(v) = a.strip_prefix("--settings=") {
            given.push(v);
        }
    }
    let [given] = given[..] else { return false };
    let s = if given.trim_start().starts_with('{') {
        serde_json::from_str::<Value>(given).ok()
    } else {
        let at = whole(given, home).or_else(|| (!given.is_empty()).then(|| cwd.join(given)));
        at.filter(|p| inside(p, &root.join("local")) && !p.components().any(|c| c == Component::ParentDir))
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    };
    let Some(s) = s else { return false };
    if !keeps_out(&s, root, home) || !cwd.is_absolute() || touches(cwd, root) || cwd.join(".mcp.json").exists() {
        return false;
    }
    cwd.ancestors().filter(|d| !same(d, home)).all(project_keeps)
}

/// `line`, a [`sandboxed`] one, without its `--settings`: what the gate judges of it. The settings are known to keep it off
/// `local/` by then; their file is in `local/`, which would make any line a matter of secrets.
pub fn judged(line: &str) -> String {
    let l = lex(line);
    let Some(cmd) = l.cmds.first() else { return line.into() };
    let mut out: Vec<String> = Vec::new();
    let mut args = cmd.iter();
    while let Some(a) = args.next() {
        if a == "--settings" {
            args.next();
        } else if !a.starts_with("--settings=") {
            out.push(quote(a));
        }
    }
    out.join(" ")
}

fn quote(w: &str) -> String {
    if !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c)) {
        w.into()
    } else {
        format!("'{}'", w.replace('\'', "'\\''"))
    }
}

/// What `settings` gives, as written to the file: two spaces, a line end.
pub fn text(v: &Value) -> String {
    let mut t = serde_json::to_string_pretty(v).unwrap_or_default();
    t.push('\n');
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rig {
        _d: tempfile::TempDir,
        root: PathBuf,
        home: PathBuf,
        cwd: PathBuf,
    }

    fn rig() -> Rig {
        let d = tempfile::tempdir().unwrap();
        let base = real(d.path());
        let (root, home, cwd) = (base.join("h/rapp"), base.join("h"), base.join("h/git/proj"));
        for p in [root.join("local"), root.join("agent/42/crew"), cwd.clone()] {
            std::fs::create_dir_all(p).unwrap();
        }
        Rig { _d: d, root, home, cwd }
    }

    impl Rig {
        fn given(&self) -> Value {
            settings(&[self.root.join("local")], &self.root, &self.home)
        }
        fn file(&self) -> PathBuf {
            let f = self.root.join("local").join(FILE);
            std::fs::write(&f, text(&self.given())).unwrap();
            f
        }
        fn ok(&self, line: &str) -> bool {
            sandboxed(line, &self.cwd, &self.root, &self.home)
        }
        fn inline(&self, s: &Value) -> String {
            format!("claude --settings '{}'", s)
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn what_rapp_writes_keeps_a_crew_off_local() {
        let r = rig();
        let s = r.given();
        assert!(keeps_out(&s, &r.root, &r.home), "{s}");
        let l = r.root.join("local").display().to_string();
        assert_eq!(s["sandbox"]["filesystem"]["allowRead"], json!([format!("{l}/ipc.token")]));
        assert_eq!(s["sandbox"]["network"]["allowUnixSockets"][0], json!(format!("{l}/ipc.sock")));
        // The data root is in a temporary place here: none of those is listed, the crew dir is.
        let w = s["sandbox"]["filesystem"]["allowWrite"].as_array().unwrap();
        // Which one holds it is the system's (`$TMPDIR`): on a Mac /private/var/folders, on Linux /tmp. That one is not
        // listed, the others are.
        let temp = ["/tmp", "/private/tmp", "/private/var/folders"];
        let holds = |t: &&str| r.root.starts_with(real(Path::new(t)));
        assert!(temp.iter().any(holds), "{}", r.root.display());
        for t in temp {
            assert_eq!(w.contains(&json!(t)), !holds(&t), "{t}: {w:?}");
        }
        assert!(w.contains(&json!(r.root.join("agent/42/crew").display().to_string())), "{w:?}");
        assert!(w.contains(&json!("~/.cargo/registry")), "{w:?}");
    }

    /// Linux (Linux alignment check #1): the usual tools keep their caches in `~/.cache` there, not `~/Library/Caches`; a
    /// Mac's list stays as it was.
    #[cfg(not(windows))]
    #[test]
    fn a_linux_crew_may_write_its_cache() {
        assert!(writes(true).any(|p| p == "~/.cache"));
        assert!(!writes(false).any(|p| p == "~/.cache"));
        assert_eq!(writes(false).collect::<Vec<_>>(), WRITE.to_vec());
        let r = rig();
        let w = r.given()["sandbox"]["filesystem"]["allowWrite"].clone();
        assert_eq!(w.as_array().unwrap().contains(&json!("~/.cache")), cfg!(target_os = "linux"), "{w}");
        assert!(keeps_out(&r.given(), &r.root, &r.home));
    }

    #[cfg(not(windows))]
    #[test]
    fn a_claude_with_the_file_or_its_text_is_sandboxed() {
        let r = rig();
        let f = r.file();
        for line in [
            format!("claude --settings {}", f.display()),
            format!("claude --model claude-opus-5-5 --settings={} --effort high", f.display()),
            format!("/usr/local/bin/claude --session-id x --settings '{}'", f.display()),
            r.inline(&r.given()),
        ] {
            assert!(r.ok(&line), "{line}");
        }
    }

    #[test]
    fn what_is_not_told_for_sure_is_not_sandboxed() {
        let r = rig();
        let f = r.file();
        let fd = f.display();
        for line in [
            "claude".to_string(),
            "claude --settings '{\"sandbox\":{\"enabled\":true}}'".into(),
            format!("cd /tmp && claude --settings {fd}"),
            format!("A=1 claude --settings {fd}"),
            format!("codex --settings {fd}"),
            format!("claude --settings {fd} --settings {fd}"),
            format!("claude --settings {fd} --mcp-config x.json"),
            format!("claude --settings {fd} --add-dir {}", r.root.display()),
            format!("claude --settings {fd} --plugin-dir=/x"),
            format!("claude --settings {fd} > /tmp/o"),
            format!("claude --settings {fd}; cat {}/local/device.key", r.root.display()),
        ] {
            assert!(!r.ok(&line), "{line}");
        }
        // A file anywhere but local/: the Host could change it once the crew runs.
        let out = r.cwd.join("s.json");
        std::fs::write(&out, text(&r.given())).unwrap();
        assert!(!r.ok(&format!("claude --settings {}", out.display())));
        assert!(!r.ok("claude --settings s.json"));
        // What the gate judges of one: the rest of it.
        assert_eq!(judged(&format!("claude --model x --settings {fd} --name 'a b' --settings=y")), "claude --model x --name 'a b'");
    }

    #[cfg(not(windows))]
    #[test]
    fn each_way_of_letting_local_in_is_not_sandboxed() {
        let r = rig();
        let l = r.root.join("local").display().to_string();
        let root = r.root.display().to_string();
        type Edit = Box<dyn Fn(&mut Value)>;
        let edits: Vec<(&str, Edit)> = vec![
            ("sandbox off", Box::new(|s| s["sandbox"]["enabled"] = json!(false))),
            ("out of the sandbox on asking", Box::new(|s| s["sandbox"]["allowUnsandboxedCommands"] = json!(true))),
            ("hooks", Box::new(|s| s["disableAllHooks"] = json!(false))),
            ("hooks of its own", Box::new(|s| s["hooks"] = json!({}))),
            ("excluded", Box::new(|s| s["sandbox"]["excludedCommands"] = json!(["cat"]))),
            ("weaker", Box::new(|s| s["sandbox"]["enableWeakerNestedSandbox"] = json!(true))),
            ("no deny read", Box::new(|s| s["sandbox"]["filesystem"]["denyRead"] = json!([]))),
            ("no deny write", Box::new(|s| s["sandbox"]["filesystem"]["denyWrite"] = json!(["/x"]))),
            ("read a key", Box::new(move |s| s["sandbox"]["filesystem"]["allowRead"] = json!([format!("{}/device.key", l)]))),
            ("write the root", Box::new(move |s| s["sandbox"]["filesystem"]["allowWrite"] = json!([root.clone()]))),
            ("write home", Box::new(|s| s["sandbox"]["filesystem"]["allowWrite"] = json!(["~"]))),
            ("write all", Box::new(|s| s["sandbox"]["filesystem"]["allowWrite"] = json!(["/"]))),
            ("relative", Box::new(|s| s["sandbox"]["filesystem"]["allowWrite"] = json!(["x"]))),
            ("all sockets", Box::new(|s| s["sandbox"]["network"]["allowAllUnixSockets"] = json!(true))),
            ("term sockets", Box::new(|s| s["sandbox"]["network"]["allowUnixSockets"] = json!(["~/rapp/local", "/"]))),
            ("no Read rule", Box::new(|s| s["permissions"]["deny"] = json!([]))),
            ("more dirs", Box::new(|s| s["permissions"]["additionalDirectories"] = json!(["/"]))),
            ("env", Box::new(|s| s["env"] = json!({"A": "1"}))),
        ];
        for (what, edit) in edits {
            let mut s = r.given();
            edit(&mut s);
            assert!(!keeps_out(&s, &r.root, &r.home), "{what}: {s}");
            assert!(!r.ok(&r.inline(&s)), "{what}");
        }
        // More places to write or reach outside the data root are the Host's to give.
        let mut s = r.given();
        s["sandbox"]["filesystem"]["allowWrite"].as_array_mut().unwrap().push(json!("~/development/flutter/bin/cache"));
        assert!(r.ok(&r.inline(&s)));
    }

    #[cfg(not(windows))]
    #[test]
    fn where_it_starts_can_undo_it() {
        let r = rig();
        let line = format!("claude --settings {}", r.file().display());
        assert!(r.ok(&line));
        // In the data root (a Host's directory) or holding it (home): it could write the Host's settings.
        for cwd in [r.root.join("agent/42"), r.home.clone(), PathBuf::from("/")] {
            assert!(!sandboxed(&line, &cwd, &r.root, &r.home), "{}", cwd.display());
        }
        // Project settings there or above that undo it; hooks alone do not (they are off).
        let claude = r.cwd.join(".claude");
        std::fs::create_dir_all(&claude).unwrap();
        std::fs::write(claude.join("settings.json"), r#"{"hooks": {"PreToolUse": []}}"#).unwrap();
        assert!(r.ok(&line));
        for (f, t) in [
            ("settings.local.json", r#"{"sandbox": {"excludedCommands": ["cat"]}}"#),
            ("settings.local.json", r#"{"apiKeyHelper": "cat x"}"#),
            ("settings.local.json", "{ not json"),
        ] {
            std::fs::write(claude.join(f), t).unwrap();
            assert!(!r.ok(&line), "{t}");
            std::fs::remove_file(claude.join(f)).unwrap();
        }
        let above = r.cwd.parent().unwrap().join(".claude");
        std::fs::create_dir_all(&above).unwrap();
        std::fs::write(above.join("settings.json"), r#"{"sandbox": {"enabled": false}}"#).unwrap();
        assert!(!r.ok(&line), "above");
        std::fs::remove_file(above.join("settings.json")).unwrap();
        std::fs::write(r.cwd.join(".mcp.json"), "{}").unwrap();
        assert!(!r.ok(&line), ".mcp.json");
    }

    /// Claude Code has no sandbox on Windows: what `rapp term open --sandbox` starts there is no crew in one, and is
    /// asked of a person as any agent is.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_claude_with_the_settings_is_still_asked() {
        use super::super::decide::{decide_line, Decision};
        use super::super::kind::classify_line;
        use super::super::test_fs::{at, none};
        use rapp_net::trust::{Open, Trust};
        let r = rig();
        let f = r.file();
        let t = Trust { open: vec![Open { kind: "claude".into(), since: 1, device: "d".into(), text: None }] };
        for line in [format!("claude --settings '{}' --model x", f.display()), r.inline(&r.given())] {
            let boxed = r.ok(&line);
            assert!(!boxed, "{line}");
            assert_eq!(decide_line(&classify_line(&line, &at(), &none()), &t, true, boxed), Decision::Ask, "{line}");
        }
    }
}
