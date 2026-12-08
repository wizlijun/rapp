//! The files a session has on its screen (spec §5): looked for only when its list is asked for. The terminal worker finds
//! what is written like a path, this device keeps what is a real file that may be handed over.

use super::grants::{Grant, How};
use super::local::{fit, here, in_time, now_ms, user_home};
use crate::state::State;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{is_separator, Component, Path, PathBuf, Prefix};
use std::sync::Arc;
use std::time::Duration;

/// How long the terminal worker has: without its answer the list is only shorter.
const LOOK_WAIT: Duration = Duration::from_secs(3);
/// Most files of one screen.
const MAX_FILES: usize = 50;
/// Most ways one file is written that a list tells.
pub(super) const MAX_SEEN: usize = 8;

/// Puts the files on the screen of session `term` on its list, and gives the ways each of them is written there now, also
/// of those that were handed over. Empty when the worker cannot tell (an older one, or a terminal from before it could be
/// read).
pub(super) async fn look(state: &Arc<State>, term: &str) -> HashMap<PathBuf, Vec<String>> {
    let (Ok((data, _)), Ok(home)) = (here(state), user_home()) else { return HashMap::new() };
    let req = json!({"op": "paths", "term": term});
    // Once more around it: starting the worker is not in its own wait.
    let asked = in_time(LOOK_WAIT, async { Ok(crate::term::local(state, &req, LOOK_WAIT).await) }).await;
    let r = asked.unwrap_or_else(|r| r);
    let written: Vec<String> = r["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    if written.is_empty() {
        return HashMap::new();
    }
    let (cwd, state, term) = (r["cwd"].as_str().map(PathBuf::from), state.clone(), term.to_string());
    let work = move || {
        let (files, at) = (found(&written, cwd.as_deref(), &home, &data), now_ms());
        // The lowest on the screen last: where there is no room for all, it stays.
        for (path, seen) in files.iter().rev() {
            state.res.add(&term, Grant { path: path.clone(), how: How::Screen, by: term.clone(), at, seen: seen.first().cloned(), ok: false });
        }
        files.into_iter().collect()
    };
    tokio::task::spawn_blocking(work).await.unwrap_or_default()
}

/// The files that `written` means and that may be handed over, links followed, each with the ways it is written; in the
/// order of `written`. Blocks.
fn found(written: &[String], cwd: Option<&Path>, home: &Path, data: &Path) -> Vec<(PathBuf, Vec<String>)> {
    let mut files: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for w in written {
        let Some((path, _)) = resolve(w, cwd, home).and_then(|p| fit(&p, home, data).ok()) else { continue };
        match files.iter().position(|(p, _)| *p == path) {
            Some(i) if files[i].1.len() < MAX_SEEN => files[i].1.push(w.clone()),
            None if files.len() < MAX_FILES => files.push((path, vec![w.clone()])),
            _ => {}
        }
    }
    files
}

/// The absolute path that `written` means to a program in `cwd`; None for a relative one when that is not known.
pub(super) fn resolve(written: &str, cwd: Option<&Path>, home: &Path) -> Option<PathBuf> {
    let path = Path::new(written);
    // Windows `\\server\…`: even asking whether it is there logs in to a server that anything on the screen can name.
    if matches!(path.components().next(), Some(Component::Prefix(p)) if !matches!(p.kind(), Prefix::Disk(_))) {
        return None;
    }
    let path = match written.strip_prefix('~').filter(|rest| rest.starts_with(is_separator)) {
        Some(rest) => home.join(rest.trim_start_matches(is_separator)),
        None if path.is_absolute() => path.to_path_buf(),
        None => cwd?.join(path),
    };
    Some(path).filter(|p| p.is_absolute())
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
        #[cfg(windows)]
        for far in [r"\\server\share\a.md", r"/\server\share\a.md", r"\\.\pipe\a.md", r"\\?\UNC\server\share\a.md"] {
            assert_eq!(resolve(far, Some(&cwd), &home), None, "{far}");
        }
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
        let look = |w: &[String], cwd| found(w, cwd, &home, &data);
        let w = ["./b.md", "docs/a.md", "docs/none.md", "./docs", "~/.ssh/id", "../data/local/t", "~/h.md", "./docs/a.md"].map(String::from);
        let s = |s: &str| s.to_string();
        let want = [(d.join("b.md"), vec![s("./b.md")]), (d.join("docs/a.md"), vec![s("docs/a.md"), s("./docs/a.md")]), (home.join("h.md"), vec![s("~/h.md")])];
        assert_eq!(look(&w, Some(&d)), want);
        assert_eq!(look(&w, None), want[2..]);

        // At most 50 files, and 8 ways for each; those of a file that is in are still taken after the 50th.
        let mut w: Vec<String> = (0..60).map(|i| format!("./{i}.md")).collect();
        for f in &w {
            fs::write(d.join(f), "x").unwrap();
        }
        w.extend((0..10).map(|i| format!("{}0.md", "./".repeat(i + 2))));
        let got = look(&w, Some(&d));
        assert_eq!((got.len(), &got[49].0), (50, &d.join("49.md")));
        assert_eq!((got[0].1.len(), got[0].1[1].as_str(), got[1].1.len()), (8, "././0.md", 1));
    }
}
