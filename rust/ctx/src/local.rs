//! This device's record of where each project's context repo is: `<root>/local/ctx.json`.
//! Shared by `rapp ctx`, `rapp canvas` and the service.

use crate::table::has_password;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Here {
    pub dir: String,
    pub repo: String,
}

pub fn local_file(root: &Path) -> PathBuf {
    rapp_net::config::local(root).join("ctx.json")
}

/// `<root>/local/ctx.json`. A missing or unreadable file is an empty table; bad entries and
/// repos carrying a password are skipped.
pub fn load_local(root: &Path) -> BTreeMap<String, Here> {
    let mut out = BTreeMap::new();
    let Ok(bytes) = std::fs::read(local_file(root)) else { return out };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else { return out };
    let Some(projects) = v.get("projects").and_then(Value::as_object) else { return out };
    for (id, e) in projects {
        let (Some(dir), Some(repo)) =
            (e.get("dir").and_then(Value::as_str), e.get("repo").and_then(Value::as_str))
        else {
            continue;
        };
        if has_password(repo) {
            continue;
        }
        out.insert(id.clone(), Here { dir: dir.into(), repo: repo.into() });
    }
    out
}

pub fn save_local(root: &Path, all: &BTreeMap<String, Here>) -> anyhow::Result<()> {
    let projects: serde_json::Map<String, Value> = all
        .iter()
        .map(|(id, h)| (id.clone(), json!({"dir": h.dir, "repo": h.repo})))
        .collect();
    let doc = json!({"v": 1, "projects": projects});
    rapp_net::config::write_private(&local_file(root), serde_json::to_string_pretty(&doc)?.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn local_round_trips_and_survives_garbage() {
        let t = tempfile::tempdir().unwrap();
        assert!(load_local(t.path()).is_empty());
        let mut m = BTreeMap::new();
        m.insert("ab12".to_string(), Here { dir: "/x/y".into(), repo: "git@h:a/b.git".into() });
        save_local(t.path(), &m).unwrap();
        assert_eq!(load_local(t.path()), m);
        let v: Value = serde_json::from_slice(&fs::read(t.path().join("local/ctx.json")).unwrap()).unwrap();
        assert_eq!(v, json!({"v":1,"projects":{"ab12":{"dir":"/x/y","repo":"git@h:a/b.git"}}}));
        fs::write(t.path().join("local/ctx.json"), "{oops").unwrap();
        assert!(load_local(t.path()).is_empty());
    }
    #[test]
    fn load_skips_bad_entries() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("local")).unwrap();
        let v = json!({"v":1,"projects":{
            "ok":{"dir":"/a","repo":"git@h:a.git"},
            "nodir":{"repo":"git@h:b.git"},
            "badtype":{"dir":1,"repo":"x"},
            "pw":{"dir":"/c","repo":"https://u:p@h/c.git"}}});
        fs::write(t.path().join("local/ctx.json"), v.to_string()).unwrap();
        let got = load_local(t.path());
        assert_eq!(got.keys().collect::<Vec<_>>(), ["ok"]);
    }
}
