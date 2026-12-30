//! What a Host handed the owner and the owner has not opened yet (rt-docs): the papers on its seat's desk at the round
//! table. Asked for with `term_ls` `docs` (`chat ls` does, as it reads the Host's row), so it comes along with the state of
//! the Host's device and never costs a request of its own. Only this device's lists know it: what was handed over here,
//! and whether the owner opened it in rApp, on any device (`Grant::opened`, set by a person's tap, `ui`).

use super::grants::{Grant, Grants, How};
use crate::state::State;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// The most items told; `unseen` counts them all.
pub const MAX_ITEMS: usize = 20;
/// How long looking whether the files are still there may take. A disk that does not tell in time leaves them as there.
const LOOK_WAIT: Duration = Duration::from_millis(300);

/// The terminals whose files are the Host's: its own (`host`, a row of `term_ls`), then those of `rows` it opened on this
/// device (`here`), its crew.
pub fn terms_of(host: &Value, rows: &[Value], here: &str) -> Vec<String> {
    let Some(id) = host["id"].as_str() else { return vec![] };
    let mut terms = vec![id.to_string()];
    for r in rows {
        let by = &r["by"];
        if by["term"] == id && by["dev"] == here {
            if let Some(t) = r["id"].as_str().filter(|t| !terms.iter().any(|x| x == t)) {
                terms.push(t.to_string());
            }
        }
    }
    terms
}

/// The files of `terms` that a program handed over (`rapp res add`: `Said`), not folders, not in the data root (`roots`,
/// the service's own), and that the owner has not opened: the latest first, each path once, with the terminal of its latest.
pub fn unopened(grants: &Grants, terms: &[String], roots: &[PathBuf]) -> Vec<(String, Grant)> {
    let mut all: Vec<(String, Grant)> = Vec::new();
    for t in terms {
        for g in grants.list(t) {
            if g.how != How::Said || g.dir || Grants::own(roots, &g.path) {
                continue;
            }
            match all.iter().position(|(_, x)| x.path == g.path) {
                // Opened in any of them is opened.
                Some(i) if g.opened || all[i].1.opened => all[i].1.opened = true,
                Some(i) if g.at > all[i].1.at => all[i] = (t.clone(), g),
                Some(_) => {}
                None => all.push((t.clone(), g)),
            }
        }
    }
    all.retain(|(_, g)| !g.opened);
    all.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| a.1.path.cmp(&b.1.path)));
    all
}

/// `docs` of those of `list` that are there (`there`, one for each, in order): `{unseen, items: [{addr, path, name, at}]}`,
/// `at` in seconds, at most [`MAX_ITEMS`]; none when there are none.
pub fn shape(device: &str, list: &[(String, Grant)], there: &[bool]) -> Option<Value> {
    let found: Vec<&(String, Grant)> = list.iter().zip(there).filter(|(_, t)| **t).map(|(x, _)| x).collect();
    if found.is_empty() {
        return None;
    }
    let items: Vec<Value> = found
        .iter()
        .take(MAX_ITEMS)
        .map(|(term, g)| {
            let path = g.path.to_string_lossy();
            let name = g.path.file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
            json!({"addr": rapp_net::res_addr::format(device, term, &path), "path": path, "name": name, "at": g.at / 1000})
        })
        .collect();
    Some(json!({"unseen": found.len(), "items": items}))
}

/// Whether each of `paths` is a file that is there; all are when the disk does not tell within [`LOOK_WAIT`], or while
/// a look before is still waiting for it (at most one thread hangs).
async fn there(paths: Vec<PathBuf>) -> Vec<bool> {
    static LOOKING: AtomicBool = AtomicBool::new(false);
    let n = paths.len();
    if n == 0 || LOOKING.swap(true, Ordering::SeqCst) {
        return vec![true; n];
    }
    let look = tokio::task::spawn_blocking(move || {
        let r: Vec<bool> = paths.iter().map(|p| is_file(p)).collect();
        LOOKING.store(false, Ordering::SeqCst);
        r
    });
    match tokio::time::timeout(LOOK_WAIT, look).await {
        Ok(Ok(r)) => r,
        _ => vec![true; n],
    }
}

fn is_file(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file())
}

/// Adds `docs` to the Host's row of `v`, this device's answer to `term_ls`; nothing when it has no Host, or no such files.
pub async fn attach(state: &Arc<State>, v: &mut Value) {
    let Ok((data, device)) = super::local::here(state) else { return };
    let Some(rows) = v["terms"].as_array() else { return };
    let Some(i) = rows.iter().position(|r| r["host_agent"] == true) else { return };
    let terms = terms_of(&rows[i], rows, &device);
    let list = unopened(&state.res, &terms, &Grants::roots_of(&data));
    let ok = there(list.iter().map(|(_, g)| g.path.clone()).collect()).await;
    if let Some(docs) = shape(&device, &list, &ok) {
        v["terms"][i]["docs"] = docs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "term:pty:1798438389T00";
    const C: &str = "term:pty:1798438390T00";

    fn said(p: &str, at: u64) -> Grant {
        Grant { path: PathBuf::from(p), how: How::Said, by: "t".into(), at, seen: None, ok: false, dir: false, opened: false }
    }

    #[test]
    fn the_hosts_terminal_and_its_crew_here() {
        let host = json!({"id": H, "host_agent": true});
        let rows = [
            host.clone(),
            json!({"id": C, "by": {"dev": "111111111", "term": H, "name": "森"}}),
            json!({"id": "term:pty:x", "by": {"dev": "222222222", "term": H, "name": "森"}}),
            json!({"id": "term:pty:y", "by": {"dev": "111111111", "term": "term:pty:other", "name": "z"}}),
            json!({"id": "term:pty:z"}),
        ];
        assert_eq!(terms_of(&host, &rows, "111111111"), [H, C]);
        assert!(terms_of(&json!({}), &rows, "111111111").is_empty());
    }

    #[test]
    fn only_files_said_and_not_opened_newest_first() {
        let s = Grants::default();
        s.add(H, said("/w/old.md", 1_000));
        s.add(H, said("/w/new.md", 5_000));
        s.add(H, Grant { dir: true, ..said("/w/dir", 6_000) });
        s.add(H, Grant { how: How::Put, ..said("/w/put.png", 7_000) });
        s.add(H, Grant { how: How::Screen, ..said("/w/screen.md", 8_000) });
        s.add(H, said("/data/files/card.md", 9_000));
        s.add(H, said("/w/seen.md", 9_500));
        assert!(s.mark_opened(H, Path::new("/w/seen.md")));
        s.add(C, said("/w/crew.md", 3_000));
        s.add("term:pty:stranger", said("/w/else.md", 9_900));
        let got = unopened(&s, &[H.into(), C.into()], &[PathBuf::from("/data")]);
        let paths: Vec<(&str, &str)> = got.iter().map(|(t, g)| (t.as_str(), g.path.to_str().unwrap())).collect();
        assert_eq!(paths, [(H, "/w/new.md"), (C, "/w/crew.md"), (H, "/w/old.md")]);
    }

    #[test]
    fn one_path_said_twice_is_one_and_opened_in_either_is_opened() {
        let s = Grants::default();
        s.add(H, said("/w/a.md", 1_000));
        s.add(C, said("/w/a.md", 2_000));
        let got = unopened(&s, &[H.into(), C.into()], &[]);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].0.as_str(), got[0].1.at), (C, 2_000));
        s.mark_opened(H, Path::new("/w/a.md"));
        assert!(unopened(&s, &[H.into(), C.into()], &[]).is_empty());
    }

    #[test]
    fn the_shape_the_round_table_reads() {
        let list: Vec<(String, Grant)> = (0..25).map(|n| (H.to_string(), said(&format!("/w/周报{n}.md"), 1_798_600_000_000 - n * 1000))).collect();
        let mut there = vec![true; 25];
        there[0] = false;
        let d = shape("297283213", &list, &there).unwrap();
        assert_eq!(d["unseen"], 24, "one that is gone is not counted");
        let items = d["items"].as_array().unwrap();
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(items[0], json!({"addr": rapp_net::res_addr::format("297283213", H, "/w/周报1.md"), "path": "/w/周报1.md", "name": "周报1.md", "at": 1_798_599_999}));
        assert_eq!(shape("297283213", &list[..1], &[false]), None);
        assert_eq!(shape("297283213", &[], &[]), None);
    }

    #[tokio::test]
    async fn what_is_gone_is_not_there() {
        let t = tempfile::tempdir().unwrap();
        let (a, d) = (t.path().join("a.md"), t.path().join("d"));
        std::fs::write(&a, "x").unwrap();
        std::fs::create_dir(&d).unwrap();
        assert_eq!(there(vec![a, t.path().join("none.md"), d]).await, [true, false, false]);
        assert!(there(vec![]).await.is_empty());
    }
}
