//! The files a session has on its screen (spec §5): looked for only when its list is asked for. The terminal worker finds
//! what is written like a path, this device keeps what is a real file that may be handed over.

use super::check::{denied, lexical, nearest, under};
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
    // Newer workers say every directory a relative path may be written from; an older one only the program's.
    let dirs: Vec<PathBuf> = match r["cwds"].as_array() {
        Some(d) => d.iter().filter_map(Value::as_str).map(PathBuf::from).collect(),
        None => r["cwd"].as_str().map(PathBuf::from).into_iter().collect(),
    };
    let host = crate::host::settings::host_dir(state);
    let work = move || {
        let starts = starts(&dirs, &home, host.as_deref());
        let files = found(disk, &written, &starts, &home, &data);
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

/// Rows of history above the screen that a tap is checked against (SF-261213-35); the terminal gives at most
/// `wire::MAX_HISTORY` (2000) of them.
pub(super) const HISTORY_LINES: u32 = 2000;

/// What the history of a session says of a file or folder a person tapped that is on no list (SF-261213-35).
#[derive(Debug, PartialEq)]
pub(super) enum InHistory {
    /// It is written there and may be handed over: it is on the list again, as one found on the screen.
    Listed,
    /// It is written there, but nothing is there any more.
    Gone,
    /// It is written there, nothing is there any more, and it is in a denied place.
    Denied,
    /// Nowhere in the history, or no file that may be handed over, or the terminal did not tell.
    Not,
}

/// Whether `path` (as asked for; a folder when `dir`) is written on the screen of session `term` or in the last
/// `HISTORY_LINES` rows of its history, as `look` would find it there. Only then it goes on the list again: what was found
/// on a screen goes off the list when the service restarts, or when 500 others push it out, while the app still shows it
/// underlined in the history. The rules are `look`'s: what a program printed and `fit` allows, nothing an asker names.
pub(super) async fn in_history(disk: Disk, state: &Arc<State>, term: &str, path: &Path, dir: bool) -> InHistory {
    let until = Instant::now() + LOOK_WAIT;
    let (Ok((data, _)), Ok(home)) = (here(state), user_home()) else { return InHistory::Not };
    let want = std::fs::canonicalize(path).unwrap_or_else(|_| lexical(path));
    let Some(name) = want.file_name().and_then(|n| n.to_str()).map(String::from) else { return InHistory::Not };
    let req = json!({"op": "paths", "term": term, "lines": HISTORY_LINES, "name": name});
    let r = timeout_at(until, crate::term::local(state, &req, LOOK_WAIT)).await.unwrap_or_default();
    // An older worker gives every path on the screen alone: those of another name are no use.
    let named = |w: &&str| Path::new(w.trim_end_matches(is_separator)).file_name().and_then(|n| n.to_str()) == Some(name.as_str());
    let written: Vec<String> = r["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(named).map(String::from).collect();
    if r["ok"] != true || written.is_empty() {
        return InHistory::Not;
    }
    let dirs: Vec<PathBuf> = match r["cwds"].as_array() {
        Some(d) => d.iter().filter_map(Value::as_str).map(PathBuf::from).collect(),
        None => r["cwd"].as_str().map(PathBuf::from).into_iter().collect(),
    };
    let host = crate::host::settings::host_dir(state);
    let target = want.clone();
    let work = move || {
        let starts = starts(&dirs, &home, host.as_deref());
        let files = found(disk, &written, &starts, &home, &data);
        if let Some((_, s)) = files.into_iter().find(|(p, s)| *p == target && s.dir == dir) {
            return (InHistory::Listed, s.seen.first().cloned());
        }
        // Written there and gone: by its text, as `may_read` tells a file on the list that is gone.
        let near = nearest(&target);
        let means = |w: &String| {
            let all = resolve(w, None, &home).into_iter().chain(starts.iter().filter_map(|s| resolve(w, Some(s), &home)));
            all.map(|p| lexical(&p)).any(|l| l == target || nearest(&l) == near)
        };
        let gone = std::fs::symlink_metadata(&target).is_err() && written.iter().any(means);
        match gone {
            true if denied(&target, &home, &data) => (InHistory::Denied, None),
            true => (InHistory::Gone, None),
            false => (InHistory::Not, None),
        }
    };
    let Some((seen, w)) = in_turn(until, state.res.turns(term).screen, work).await else { return InHistory::Not };
    if seen == InHistory::Listed {
        state.res.add(term, Grant { path: want, how: How::Screen, by: term.into(), at: now_ms(), seen: w, ok: false, dir });
    }
    seen
}

/// The files and folders that `written` means and that may be handed over, links followed, in the order of `written`. A
/// relative one is looked for in `starts` ([`starts`]), in order. Blocks.
fn found(disk: Disk, written: &[String], starts: &[PathBuf], home: &Path, data: &Path) -> Vec<(PathBuf, Shown)> {
    let mut files: Vec<(PathBuf, Shown)> = Vec::new();
    for w in written {
        let Some(path) = pick(w, starts, home) else { continue };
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

/// Most levels a relative path is looked for above a directory it may be written from.
const MAX_UP: usize = 8;

/// Where a relative path on a screen is looked for, in order (SF-261213-30): `dirs` (the foreground program's directory, the
/// one its shell reported, the one the terminal opened in), then the levels above each of them ([`above`]), then the Host's
/// directory; each once, none on a server. Blocks: each level is asked whether it holds `.git`, nothing more.
fn starts(dirs: &[PathBuf], home: &Path, host: Option<&Path>) -> Vec<PathBuf> {
    let windows = cfg!(windows);
    let near = |p: &Path| p.is_absolute() && !on_a_share(strip_verbatim_drive(&p.to_string_lossy()), windows) && !by_a_server(p);
    let dirs: Vec<&PathBuf> = dirs.iter().filter(|d| near(d)).collect();
    let mut out: Vec<PathBuf> = Vec::new();
    let ups = dirs.iter().flat_map(|d| above(d, home));
    for p in dirs.iter().map(|d| d.to_path_buf()).chain(ups).chain(host.filter(|h| near(h)).map(Path::to_path_buf)) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// The directories above `dir`, nearest first, up to its git repository's root (the first that holds `.git`) or home where
/// there is none, at most `MAX_UP` levels; never home's own parents. None for the root of a repository, for home and what is
/// above it, and outside home when no repository root is within reach.
fn above(dir: &Path, home: &Path) -> Vec<PathBuf> {
    let is_home = |p: &Path| under(p, home) && under(home, p);
    let root = |p: &Path| p.join(".git").exists();
    if under(home, dir) || root(dir) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for up in dir.ancestors().skip(1).take(MAX_UP) {
        if under(home, up) && !is_home(up) {
            break;
        }
        out.push(up.to_path_buf());
        if is_home(up) || root(up) {
            return out;
        }
    }
    if under(dir, home) { out } else { Vec::new() }
}

/// The absolute path `written` means: as [`resolve`] has it when that needs no directory; a relative one in the first of
/// `starts` that has something there (a file or a folder, links followed). None when it is in none. Blocks.
fn pick(written: &str, starts: &[PathBuf], home: &Path) -> Option<PathBuf> {
    resolve(written, None, home).or_else(|| starts.iter().filter_map(|s| resolve(written, Some(s), home)).find(|p| std::fs::metadata(p).is_ok()))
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
        let look = |w: &[String], cwd: Option<&PathBuf>| found(disk, w, &cwd.into_iter().cloned().collect::<Vec<_>>(), &home, &data);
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

    /// A tree for SF-261213-30: `home`, a repository `home/r` with `stat/x.md`, its subfolder `home/r/sub`, and `data`.
    struct Tree { _t: tempfile::TempDir, root: PathBuf, home: PathBuf, data: PathBuf, repo: PathBuf }

    fn tree() -> Tree {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (home, data) = (root.join("home"), root.join("data"));
        let repo = home.join("r");
        for d in [repo.join(".git"), repo.join("stat"), repo.join("sub/deep"), data.join("local"), home.join(".ssh")] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(repo.join("stat/x.md"), "x").unwrap();
        Tree { _t: t, root, home, data, repo }
    }

    const DISK: Disk = Disk { fit: crate::res::local::fit, fit_dir: crate::res::local::fit_dir, size_of: |_| None, dir_there: |_| false };

    impl Tree {
        /// What `written` means to a terminal whose directories are `dirs` (program's, shell's, opened in) and Host `host`.
        fn means(&self, written: &str, dirs: &[&Path], host: Option<&Path>) -> Option<(PathBuf, bool)> {
            let dirs: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
            let got = found(DISK, &[written.to_string()], &starts(&dirs, &self.home, host), &self.home, &self.data);
            got.into_iter().next().map(|(p, s)| (p, s.dir))
        }
    }

    /// Cause ① of SF-261213-30: the program's directory not known. Before, a relative path was dropped; now the directory the
    /// terminal opened in (or the shell's) stands in.
    #[test]
    fn no_program_directory_but_the_one_it_opened_in() {
        let t = tree();
        assert_eq!(t.means("stat/x.md", &[], None), None, "nothing known: nothing found, as before");
        // Before: with no program directory a relative path was not even tried (`resolve_on`'s `cwd?`).
        assert_eq!(resolve("stat/x.md", None, &t.home), None);
        assert_eq!(t.means("stat/x.md", &[&t.repo], None), Some((t.repo.join("stat/x.md"), false)));
    }

    /// Cause ② of SF-261213-30: written from the repository's root while the program is in a folder of it.
    #[test]
    fn a_file_at_the_repository_root_above_the_program() {
        let t = tree();
        let want = Some((t.repo.join("stat/x.md"), false));
        // Before: joined to the program's directory only, where there is no such file.
        let before = resolve("stat/x.md", Some(&t.repo.join("sub")), &t.home).unwrap();
        assert_eq!(crate::res::local::fit(&before, &t.home, &t.data), Err("no file"));
        assert_eq!(t.means("stat/x.md", &[&t.repo.join("sub")], None), want);
        assert_eq!(t.means("stat/x.md", &[&t.repo.join("sub/deep")], None), want);
        // Full-width brackets around it are cut off on the device (paths.rs), so this is what reaches here.
        assert_eq!(t.means("（stat/x.md）", &[&t.repo.join("sub")], None), None);
        // A folder: one level, as tapped.
        assert_eq!(t.means("stat", &[&t.repo.join("sub")], None), Some((t.repo.join("stat"), true)));
        assert_eq!(t.means("stat/", &[&t.repo.join("sub")], None), Some((t.repo.join("stat"), true)));
    }

    #[test]
    fn the_shell_directory_when_the_program_has_none_there() {
        let t = tree();
        let other = t.root.join("elsewhere");
        fs::create_dir_all(&other).unwrap();
        // The program's first; the shell's when the program's has nothing of that name.
        assert_eq!(t.means("stat/x.md", &[&other, &t.repo, &t.home], None), Some((t.repo.join("stat/x.md"), false)));
        fs::create_dir_all(other.join("stat")).unwrap();
        fs::write(other.join("stat/x.md"), "o").unwrap();
        assert_eq!(t.means("stat/x.md", &[&other, &t.repo], None), Some((other.join("stat/x.md"), false)));
        assert_eq!(t.means("stat/x.md", &[&t.repo, &other], None), Some((t.repo.join("stat/x.md"), false)));
    }

    #[test]
    fn two_files_of_one_name_the_first_start_wins_and_the_path_is_absolute() {
        let t = tree();
        // A file at the root, and one beside the program: the program's, before the levels above it.
        let sub = t.repo.join("sub");
        fs::create_dir_all(sub.join("stat")).unwrap();
        fs::write(sub.join("stat/x.md"), "near").unwrap();
        let got = t.means("stat/x.md", &[&sub], None).unwrap().0;
        assert_eq!(got, sub.join("stat/x.md"));
        assert!(got.is_absolute());
        // The levels above every directory come after all the directories: the opened-in one before the program's root.
        let opened = t.root.join("opened");
        fs::create_dir_all(opened.join("stat")).unwrap();
        fs::write(opened.join("stat/x.md"), "o").unwrap();
        assert_eq!(t.means("stat/x.md", &[&t.repo.join("sub/deep"), &opened], None).unwrap().0, opened.join("stat/x.md"));
    }

    #[test]
    fn the_host_directory_last() {
        let t = tree();
        let host = t.root.join("rapp/agent/7");
        fs::create_dir_all(host.join("stat")).unwrap();
        fs::write(host.join("stat/r.md"), "h").unwrap();
        fs::write(host.join("stat/x.md"), "h").unwrap();
        assert_eq!(t.means("stat/r.md", &[&t.repo.join("sub")], Some(&host)), Some((host.join("stat/r.md"), false)));
        assert_eq!(t.means("stat/x.md", &[&t.repo.join("sub")], Some(&host)), Some((t.repo.join("stat/x.md"), false)));
        assert_eq!(t.means("stat/r.md", &[], Some(&host)), Some((host.join("stat/r.md"), false)));
    }

    #[test]
    fn never_above_home() {
        let t = tree();
        // No repository: up to home, home too, not beyond it.
        let p = t.home.join("p/q");
        fs::create_dir_all(&p).unwrap();
        fs::write(t.home.join("h.md"), "h").unwrap();
        fs::write(t.root.join("above.md"), "a").unwrap();
        assert_eq!(t.means("h.md", &[&p], None), Some((t.home.join("h.md"), false)));
        assert_eq!(t.means("above.md", &[&p], None), None);
        assert_eq!(t.means("above.md", &[&t.home], None), None);
        assert_eq!(above(&p, &t.home), [t.home.join("p"), t.home.clone()]);
        // From home, or above it: nothing more.
        assert_eq!((above(&t.home, &t.home), above(&t.root, &t.home)), (vec![], vec![]));
        // Not above the repository's root either.
        fs::write(t.home.join("r.md"), "r").unwrap();
        assert_eq!(t.means("r.md", &[&t.repo.join("sub")], None), None);
        assert_eq!(above(&t.repo.join("sub/deep"), &t.home), [t.repo.join("sub"), t.repo.clone()]);
        assert_eq!(above(&t.repo, &t.home), Vec::<PathBuf>::new());
        // Outside home, only up to a repository within reach.
        let out = t.root.join("o/a/b");
        fs::create_dir_all(&out).unwrap();
        assert_eq!(above(&out, &t.home), Vec::<PathBuf>::new());
        fs::create_dir_all(t.root.join("o/.git")).unwrap();
        assert_eq!(above(&out, &t.home), [t.root.join("o/a"), t.root.join("o")]);
    }

    #[test]
    fn at_most_eight_levels_up() {
        let t = tree();
        let deep = (0..9).fold(t.repo.clone(), |p, i| p.join(i.to_string()));
        fs::create_dir_all(&deep).unwrap();
        let ups = above(&deep, &t.home);
        assert_eq!((ups.len(), ups.contains(&t.repo)), (8, false));
        assert_eq!(t.means("stat/x.md", &[&deep], None), None);
        assert_eq!(t.means("stat/x.md", &[deep.parent().unwrap()], None).unwrap().0, t.repo.join("stat/x.md"));
    }

    /// Cause ③ of SF-261213-30: the rules of res/check.rs hold for what is found this way, and the first place that has the
    /// name decides: a refused one is not passed over for another.
    #[test]
    fn hidden_and_denied_are_still_refused() {
        let t = tree();
        // A hidden folder is no item, also when found above.
        assert_eq!(t.means(".git", &[&t.repo.join("sub")], None), None);
        // The data root's local/, from the data root and from a level above a folder in it.
        fs::write(t.data.join("local/t"), "secret").unwrap();
        fs::create_dir_all(t.data.join("x")).unwrap();
        assert_eq!(t.means("local/t", &[&t.data], None), None);
        // ~/.ssh, from home.
        fs::write(t.home.join(".ssh/id"), "k").unwrap();
        assert_eq!(t.means(".ssh/id", &[&t.repo.join("sub")], None), None);
        // Refused where it is first found, though a later start has a plain one.
        let plain = t.root.join("plain");
        fs::create_dir_all(plain.join("local")).unwrap();
        fs::write(plain.join("local/t"), "ok").unwrap();
        assert_eq!(t.means("local/t", &[&t.data, &plain], None), None);
        assert_eq!(t.means("local/t", &[&plain, &t.data], None), Some((plain.join("local/t"), false)));
        // Cause ③ is not what failed the example: `stat/` in a repository or a Host directory is no denied place.
        assert!(!crate::res::check::denied(&t.repo.join("stat/x.md"), &t.home, &t.data));
    }

}
