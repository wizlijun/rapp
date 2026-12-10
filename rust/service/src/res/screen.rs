//! The files a session has on its screen (spec §5): looked for only when its list is asked for. The terminal worker finds
//! what is written like a path, this device keeps what is a real file that may be handed over.

use super::check::under;
use super::grants::{Grant, How};
use super::local::{here, in_turn, now_ms, user_home, Disk};
use crate::state::State;
use rapp_conn::res::fetch::MAX_SEEN;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{is_separator, Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout_at, Instant};

/// How long all of `look` has, the worker and the disk: without it the list only says less.
const LOOK_WAIT: Duration = Duration::from_secs(3);
/// Most files and folders of one screen.
const MAX_FILES: usize = 50;

/// A file or folder as `look` found it.
#[derive(Debug, PartialEq)]
pub(super) struct Shown {
    /// None: gone. A folder that is there has 0.
    pub size: Option<u64>,
    /// The ways it is written on the screen; empty when it is not there any more.
    pub seen: Vec<String>,
    pub dir: bool,
}

/// Puts the files and folders on the screen of session `term` on its list, and gives them as they are now, also those that
/// were handed over; and the ones found earlier that nobody tapped. The second value is whether the screen was read and
/// checked: not when the worker cannot tell (it is busy or an older one, or the terminal is from before it could be read),
/// and when a file check hangs: a path on the screen can lead to a mount whose server is gone.
pub(super) async fn look(disk: Disk, state: &Arc<State>, term: &str) -> (HashMap<PathBuf, Shown>, bool) {
    let until = Instant::now() + LOOK_WAIT;
    let (Ok((data, _)), Ok(home)) = (here(state), user_home()) else { return (HashMap::new(), false) };
    let req = json!({"op": "paths", "term": term});
    let r = timeout_at(until, crate::term::local(state, &req, LOOK_WAIT)).await.unwrap_or_default();
    let read = r["ok"] == true && r["paths"].is_array();
    let written: Vec<String> = r["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    let before: Vec<(PathBuf, bool)> = state.res.list(term).into_iter().filter(Grant::untapped).map(|g| (g.path, g.dir)).collect();
    if written.is_empty() && before.is_empty() {
        return (HashMap::new(), read);
    }
    let cwd = r["cwd"].as_str().map(PathBuf::from);
    let work = move || {
        let files = found(disk, &written, cwd.as_deref(), &home, &data);
        let off = before.into_iter().filter(|(p, _)| !files.iter().any(|(f, _)| f == p));
        let off: Vec<_> = off.map(|(p, dir)| (if dir { (disk.dir_there)(&p).then_some(0) } else { (disk.size_of)(&p) }, p, dir)).collect();
        (files, off)
    };
    let Some((files, off)) = in_turn(until, state.res.turns(term).screen, work).await else { return (HashMap::new(), false) };
    let at = now_ms();
    // Only now: one that hung may end when the session has long done so. The lowest on the screen last: where there is no
    // room for all, it stays.
    for (path, s) in files.iter().rev() {
        state.res.add(term, Grant { path: path.clone(), how: How::Screen, by: term.into(), at, seen: s.seen.first().cloned(), ok: false, dir: s.dir });
    }
    let off = off.into_iter().map(|(size, p, dir)| (p, Shown { size, seen: Vec::new(), dir }));
    (files.into_iter().chain(off).collect(), read)
}

/// The files and folders that `written` means and that may be handed over, links followed, in the order of `written`.
/// Blocks.
fn found(disk: Disk, written: &[String], cwd: Option<&Path>, home: &Path, data: &Path) -> Vec<(PathBuf, Shown)> {
    let mut files: Vec<(PathBuf, Shown)> = Vec::new();
    for w in written {
        let Some(path) = resolve(w, cwd, home) else { continue };
        let fitted = match (disk.fit)(&path, home, data) {
            Err("not a file") => (disk.fit_dir)(&path, home, data).map(|p| (p, 0, true)),
            f => f.map(|(p, size)| (p, size, false)),
        };
        let Ok((path, size, dir)) = fitted else { continue };
        match files.iter().position(|(p, _)| *p == path) {
            Some(i) if files[i].1.seen.len() < MAX_SEEN => files[i].1.seen.push(w.clone()),
            None if files.len() < MAX_FILES => files.push((path, Shown { size: Some(size), seen: vec![w.clone()], dir })),
            _ => {}
        }
    }
    files
}

/// Where macOS looks for a server of the name that follows, and the same places by their other names.
const SERVERS: [&str; 4] = ["/net", "/Network/Servers", "/System/Volumes/Data/net", "/System/Volumes/Data/Network/Servers"];

/// Whether the way to the absolute `path`, by its text, goes through one of `SERVERS`.
fn by_a_server(path: &Path) -> bool {
    let mut at = PathBuf::new();
    cfg!(target_os = "macos")
        && path.components().any(|c| {
            match c {
                Component::CurDir => {}
                // Above the root is the root.
                Component::ParentDir => drop(at.pop()),
                c => at.push(c),
            }
            SERVERS.iter().any(|s| under(&at, Path::new(s)))
        })
}

/// Whether `path` is a `\\server\…`, `\\.\…` or `\\?\…` of Windows, by its text: even asking whether it is there logs in to a
/// server that anything on the screen can name.
fn on_a_share(path: &str, windows: bool) -> bool {
    windows && path.chars().take_while(|c| matches!(c, '/' | '\\')).count() >= 2
}

/// Strips a Windows verbatim local drive prefix (`\\?\C:\…`, produced e.g. by `fs::canonicalize`) without
/// touching UNC shares (`\\?\UNC\…`) or device paths (`\\.\…`).
fn strip_verbatim_drive(path: &str) -> &str {
    if let Some(rest) = path.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
            return rest;
        }
    }
    path
}

/// The absolute path that `written` means to a program in `cwd`; None for a relative one when that is not known, and for one
/// on a server.
pub(super) fn resolve(written: &str, cwd: Option<&Path>, home: &Path) -> Option<PathBuf> {
    resolve_on(written, cwd, home, cfg!(windows))
}

fn resolve_on(written: &str, cwd: Option<&Path>, home: &Path, windows: bool) -> Option<PathBuf> {
    if on_a_share(written, windows) {
        return None;
    }
    let path = Path::new(written);
    let path = match written.strip_prefix('~').filter(|rest| rest.starts_with(is_separator)) {
        Some(rest) => home.join(rest.trim_start_matches(is_separator)),
        None if path.is_absolute() => path.to_path_buf(),
        None => cwd?.join(path),
    };
    // Where `cwd` or `home` is on a share, so is what is joined to it; a local verbatim drive (`\\?\C:\…`) is not a share.
    Some(path).filter(|p| {
        p.is_absolute()
            && !on_a_share(strip_verbatim_drive(&p.to_string_lossy()), windows)
            && !by_a_server(p)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resolve_table() {
        let root = if cfg!(windows) { "C:/" } else { "/" };
        let at = |p: &str| PathBuf::from(format!("{root}{p}"));
        let (cwd, home) = (at("w/d"), at("home/u"));
        let abs = format!("{root}x/a.md");
        for (written, with, without) in [
            ("~/a", Some(at("home/u/a")), Some(at("home/u/a"))),
            ("~//x/a", Some(at("home/u/x/a")), Some(at("home/u/x/a"))),
            (abs.as_str(), Some(at("x/a.md")), Some(at("x/a.md"))),
            ("./a", Some(at("w/d/./a")), None),
            ("../a", Some(at("w/d/../a")), None),
            ("d/a.md", Some(at("w/d/d/a.md")), None),
            // Another user's home is not looked up: a directory of that name.
            ("~u/a.md", Some(at("w/d/~u/a.md")), None),
        ] {
            assert_eq!(resolve(written, Some(&cwd), &home), with, "{written}");
            assert_eq!(resolve(written, None, &home), without, "{written}");
        }
        assert_eq!(resolve("./a", Some(Path::new("w")), &home), None);
        // Whatever is asked for there, the system looks for a server of that name.
        #[cfg(target_os = "macos")]
        {
            let at = |w: &str, cwd: &str| resolve(w, Some(Path::new(cwd)), &home);
            for far in ["/net/h/a.md", "/net/h", "/NET/h/a.md", "//net/./h/a.md", "/x/../net/h/a.md", "/../net/h/a.md", "/../../../net/h/a.md", "/tmp/../../net/h/a.md",
                "/Network/Servers/h/a.md", "/x/../Network/Servers/h/a.md", "/System/Volumes/Data/net/h/a.md", "/System/Volumes/Data/Network/Servers/h/a.md",
                "../../net/h/a.md", "../../../../net/h/a.md", "~/../../net/h/a.md",
                // Asked for on the way.
                "/net/h/../../w/a.md"]
            {
                assert_eq!(at(far, "/w/d"), None, "{far}");
            }
            assert_eq!((at("h/a.md", "/net"), at("./a.md", "/Network/Servers/h")), (None, None));
            for near in ["/network/a.md", "/nets/a.md", "/w/net/h/a.md", "/Network/a.md"] {
                assert_eq!(at(near, "/w/d"), Some(near.into()), "{near}");
            }
            assert_eq!(at("net/h/a.md", "/w/d"), Some("/w/d/net/h/a.md".into()));
        }
    }

    #[test]
    fn a_share_of_windows_is_not_asked_for() {
        let root = if cfg!(windows) { "C:/" } else { "/" };
        let at = |p: &str| PathBuf::from(format!("{root}{p}"));
        let (cwd, home) = (at("w/d"), at("home/u"));
        for (written, far) in [
            (r"\\server\share\a.md", true),
            ("//server/share/a.md", true),
            (r"/\server\share\a.md", true),
            (r"\/server/share/a.md", true),
            (r"\\.\pipe\a.md", true),
            (r"\\?\UNC\server\share\a.md", true),
            (r"\\?\C:\a.md", true),
            (r"C:\a\b.md", false),
            ("C:/a", false),
            (r"C:\\a\b.md", false),
            (r"\a.md", false),
            ("/a.md", false),
            (r"d\\a.md", false),
            ("d//a.md", false),
            ("", false),
        ] {
            assert_eq!((on_a_share(written, true), on_a_share(written, false)), (far, false), "{written}");
            if far {
                assert_eq!(resolve_on(written, Some(&cwd), &home, true), None, "{written}");
            }
        }
        // A shell in a share, and a home on one. Elsewhere two slashes are one.
        let share = Path::new("//server/share");
        for (written, cwd, home) in [("d/a.md", share, home.as_path()), ("./a.md", share, &home), ("~/a.md", &cwd, share)] {
            assert_eq!(resolve_on(written, Some(cwd), home, true), None, "{written}");
            assert!(resolve_on(written, Some(cwd), home, false).is_some_and(|p| p.starts_with(share)), "{written}");
        }
        let abs = at("x/a.md");
        assert_eq!(resolve_on(abs.to_str().unwrap(), Some(share), &home, true), Some(abs));
    }

    #[test]
    fn real_files_are_found_with_every_way_they_are_written() {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (home, data, d) = (root.join("home"), root.join("data"), root.join("d"));
        for dir in [home.join(".ssh"), data.join("local"), d.join("docs")] {
            fs::create_dir_all(dir).unwrap();
        }
        for f in [home.join(".ssh/id"), home.join("h.md"), data.join("local/t"), d.join("docs/a.md"), d.join("b.md")] {
            fs::write(f, "x").unwrap();
        }
        let disk = Disk { fit: crate::res::local::fit, fit_dir: crate::res::local::fit_dir, size_of: |_| None, dir_there: |_| false };
        let look = |w: &[String], cwd| found(disk, w, cwd, &home, &data);
        let w = ["./b.md", "docs/a.md", "docs/none.md", "./docs", "~/.ssh/id", "../data/local/t", "~/h.md", "./docs/a.md"].map(String::from);
        let s = |seen: &[&str]| Shown { size: Some(1), seen: seen.iter().map(|s| s.to_string()).collect(), dir: false };
        let folder = Shown { size: Some(0), seen: vec!["./docs".into()], dir: true };
        let want = [(d.join("b.md"), s(&["./b.md"])), (d.join("docs/a.md"), s(&["docs/a.md", "./docs/a.md"])), (d.join("docs"), folder), (home.join("h.md"), s(&["~/h.md"]))];
        assert_eq!(look(&w, Some(&d)), want);
        assert_eq!(look(&w, None), want[3..]);

        // At most 50 files, and 8 ways for each; those of a file that is in are still taken after the 50th.
        let mut w: Vec<String> = (0..60).map(|i| format!("./{i}.md")).collect();
        for f in &w {
            fs::write(d.join(f), "x").unwrap();
        }
        w.extend((0..10).map(|i| format!("{}0.md", "./".repeat(i + 2))));
        let got = look(&w, Some(&d));
        assert_eq!((got.len(), &got[49].0), (50, &d.join("49.md")));
        let seen = |i: usize| &got[i].1.seen;
        assert_eq!((seen(0).len(), seen(0)[1].as_str(), seen(1).len()), (8, "././0.md", 1));
    }
}
