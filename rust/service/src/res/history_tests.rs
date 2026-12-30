//! SF-261213-35: what a session wrote and what then went into its history opens on a person's tap, as what is on its
//! screen does; what it never wrote does not, and one that is gone says so.

#[cfg(unix)]
use super::dir;
#[cfg(unix)]
use super::grants::Grants;
use super::grants::{Grant, How, MAX_GRANTS};
use super::local::open;
use super::local::tests::T;
use crate::term_cmd::tests::{dev, Dev};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the terminal of `T` has written: on its screen, and above it in its history (newest last).
#[derive(Default)]
struct Shown {
    screen: Vec<String>,
    history: Vec<String>,
    /// An older worker: `lines` and `name` are not known to it.
    old: bool,
}

type Screen = Arc<Mutex<Shown>>;

/// The answer of a worker to `paths`, as `rust/term` gives it: the screen, with `lines` the history too, with `name` only
/// that name.
fn answer(shown: &Screen, cwd: &Path, req: &Value) -> Option<Value> {
    if req["op"] == "list" {
        return Some(json!({"terms": [{"id": T}]}));
    }
    let s = shown.lock().unwrap();
    let mut paths: Vec<String> = s.screen.clone();
    if !s.old && req["lines"].as_u64().unwrap_or(0) > 0 {
        paths.extend(s.history.iter().rev().cloned());
    }
    if let (false, Some(name)) = (s.old, req["name"].as_str()) {
        paths.retain(|p| Path::new(p.trim_end_matches('/')).file_name().and_then(|n| n.to_str()) == Some(name));
    }
    Some(json!({"ok": true, "term": T, "cwd": cwd, "cwds": [cwd], "paths": paths}))
}

/// A directory outside the data root, links followed, and a service whose session `T` runs there.
async fn session(shown: &Screen) -> (Dev, tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let cwd = fs::canonicalize(t.path()).unwrap();
    let (s, c) = (shown.clone(), cwd.clone());
    (dev(move |req| answer(&s, &c, req)).await, t, cwd)
}

/// The list of `T` as an app asks for it, which is when `look` reads the screen.
async fn list(d: &Dev) -> Value {
    super::local::list(&d.svc.state, T, true).await
}

/// A person's tap on `path`: the error, or "ok".
async fn tap(d: &Dev, path: &Path) -> String {
    match open(&d.svc.state, T, path.to_str().unwrap(), true, ("local", None)).await {
        Ok(_) => "ok".into(),
        Err(e) => e["error"].as_str().unwrap_or("?").into(),
    }
}

/// `text` written on the screen, then pushed up into the history by a screen of other output.
fn scrolled_off(shown: &Screen, text: &str) {
    let mut s = shown.lock().unwrap();
    s.history.push(text.into());
    s.screen = vec!["./other.md".into()];
}

fn listed(d: &Dev, path: &Path) -> bool {
    d.svc.state.res.list(T).iter().any(|g| g.path == path)
}

/// Written, then pushed into the history before any list was asked for (output that ran past, or a terminal not in
/// view): before, the device knew only its screen and refused.
#[tokio::test]
async fn a_path_written_into_the_history_opens() {
    let shown = Screen::default();
    let (d, _t, cwd) = session(&shown).await;
    fs::write(cwd.join("a.md"), "x").unwrap();
    fs::write(cwd.join("other.md"), "o").unwrap();
    scrolled_off(&shown, "./a.md");
    list(&d).await;
    assert!(!listed(&d, &cwd.join("a.md")), "the list looks at the screen only");
    assert_eq!(tap(&d, &cwd.join("a.md")).await, "ok");
    assert!(d.svc.state.res.list(T).iter().any(|g| g.path == cwd.join("a.md") && g.ok), "tapped, on the list");
}

/// Found on the screen, still underlined in the app's history, and then the service restarts (every update does): what
/// was found on a screen and never tapped is not kept in the file.
#[cfg(unix)]
#[tokio::test]
async fn a_path_in_the_history_opens_after_a_restart() {
    let shown = Screen::default();
    let (d, _t, cwd) = session(&shown).await;
    let a = cwd.join("a.md");
    fs::write(&a, "x").unwrap();
    shown.lock().unwrap().screen = vec!["./a.md".into()];
    list(&d).await;
    assert!(listed(&d, &a));
    scrolled_off(&shown, "./a.md");
    d.svc.state.res.save().unwrap();
    let (s, c) = (shown.clone(), cwd.clone());
    let d = d.restart(move |req| answer(&s, &c, req)).await;
    assert!(!listed(&d, &a), "a restart loses it");
    let (kept, _) = Grants::load(&d.dir.path().join("local"));
    assert!(kept.list(T).is_empty());
    assert_eq!(tap(&d, &a).await, "ok");
}

/// Found on the screen, then 500 more files found on it push it off the list (the oldest untapped go first).
#[tokio::test]
async fn a_path_in_the_history_opens_after_500_more() {
    let shown = Screen::default();
    let (d, _t, cwd) = session(&shown).await;
    let a = cwd.join("a.md");
    fs::write(&a, "x").unwrap();
    shown.lock().unwrap().screen = vec!["./a.md".into()];
    list(&d).await;
    assert!(listed(&d, &a));
    scrolled_off(&shown, "./a.md");
    for i in 0..MAX_GRANTS {
        let p = cwd.join(format!("{i}.md"));
        d.svc.state.res.add(T, Grant { path: p, how: How::Screen, by: T.into(), at: 2, seen: None, ok: false, dir: false, opened: false });
    }
    assert_eq!(d.svc.state.res.list(T).len(), MAX_GRANTS);
    assert!(!listed(&d, &a), "pushed off the list");
    assert_eq!(tap(&d, &a).await, "ok");
    assert_eq!(d.svc.state.res.list(T).len(), MAX_GRANTS);
}

/// The rules stay: a file the session never wrote is not given, nor one it wrote in a denied place; an older worker,
/// which tells only its screen, gives nothing more than before.
#[tokio::test]
async fn what_the_history_does_not_have_is_not_given() {
    let shown = Screen::default();
    let (d, _t, cwd) = session(&shown).await;
    fs::write(cwd.join("a.md"), "x").unwrap();
    fs::write(cwd.join("never.md"), "n").unwrap();
    scrolled_off(&shown, "./a.md");
    assert_eq!(tap(&d, &cwd.join("never.md")).await, "not handed over");
    // One of the same name elsewhere is not the one written.
    let other = cwd.join("sub");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("a.md"), "y").unwrap();
    assert_eq!(tap(&d, &other.join("a.md")).await, "not handed over");
    // The data root's local/ is never given, written or not.
    let secret = d.dir.path().join("local/service.json");
    shown.lock().unwrap().history.push(secret.to_str().unwrap().into());
    assert_eq!(tap(&d, &secret).await, "not handed over");
    shown.lock().unwrap().old = true;
    assert_eq!(tap(&d, &cwd.join("a.md")).await, "not handed over");
    assert!(!listed(&d, &cwd.join("never.md")) && !listed(&d, &other.join("a.md")) && !listed(&d, &cwd.join("a.md")));
}

/// Written in the history and deleted since: the tap is told it is gone, not that it is on no list.
#[tokio::test]
async fn a_path_in_the_history_that_was_deleted_is_gone() {
    let shown = Screen::default();
    let (d, _t, cwd) = session(&shown).await;
    scrolled_off(&shown, "./a.md");
    fs::write(cwd.join("a.md"), "x").unwrap();
    fs::remove_file(cwd.join("a.md")).unwrap();
    assert_eq!(tap(&d, &cwd.join("a.md")).await, "gone");
    assert_eq!(tap(&d, &cwd.join("b.md")).await, "not handed over");
}

/// A folder in the history opens as a file does.
#[cfg(unix)]
#[tokio::test]
async fn a_folder_in_the_history_opens() {
    let shown = Screen::default();
    let (d, _t, cwd) = session(&shown).await;
    fs::create_dir_all(cwd.join("docs")).unwrap();
    fs::write(cwd.join("docs/a.md"), "x").unwrap();
    scrolled_off(&shown, "docs/");
    let r = dir::list(&d.svc.state, T, cwd.join("docs").to_str().unwrap(), ("local", None)).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = dir::list(&d.svc.state, T, cwd.join("never").to_str().unwrap(), ("local", None)).await;
    assert_eq!(r["error"], "not handed over", "{r}");
}
