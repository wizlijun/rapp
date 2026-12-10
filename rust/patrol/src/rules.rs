//! The Host's rule files (`watch` of the config): when each was last changed, and how big it is.

use std::collections::BTreeMap;
use std::path::Path;

/// Path in the Host's directory, with `/` → (modified, Unix seconds; size).
pub type Marks = BTreeMap<String, (u64, u64)>;

/// How deep a watched directory is looked into.
const DEPTH: usize = 8;

pub fn marks(dir: &Path, watch: &[String]) -> Marks {
    let mut m = Marks::new();
    for w in watch {
        let Ok(p) = crate::config::rel(dir, w) else { continue };
        let key = w.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".").collect::<Vec<_>>().join("/");
        walk(&p, &key, 0, &mut m);
    }
    m
}

fn walk(p: &Path, key: &str, depth: usize, m: &mut Marks) {
    // Links are not followed: a loop would never end, and one out of the directory is not a rule of the Host's.
    let Ok(meta) = std::fs::symlink_metadata(p) else { return };
    if meta.is_dir() {
        if depth >= DEPTH {
            return;
        }
        let Ok(rd) = std::fs::read_dir(p) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            walk(&e.path(), &format!("{key}/{name}"), depth + 1, m);
        }
    } else if meta.is_file() {
        let t = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        m.insert(key.to_string(), (t, meta.len()));
    }
}

/// What changed since `old`; none before: nothing.
pub fn diff(old: Option<&Marks>, new: &Marks) -> Vec<String> {
    let Some(old) = old else { return Vec::new() };
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter_map(|k| match (old.get(k), new.get(k)) {
            (Some(_), None) => Some(format!("{k} 被删了")),
            (None, Some(_)) => Some(format!("多了 {k}")),
            (Some(a), Some(b)) if a != b => Some(format!("{k} 被改了")),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_marks_change() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("巡检清单.md"), "a").unwrap();
        std::fs::create_dir_all(d.join(".claude/skills/x")).unwrap();
        std::fs::write(d.join(".claude/skills/x/SKILL.md"), "s").unwrap();
        let watch: Vec<String> = ["巡检清单.md", "角色说明.md", ".claude/skills"].map(String::from).to_vec();
        let a = marks(d, &watch);
        assert_eq!(a.keys().collect::<Vec<_>>(), [".claude/skills/x/SKILL.md", "巡检清单.md"]);
        assert!(diff(None, &a).is_empty());
        std::fs::write(d.join("巡检清单.md"), "abc").unwrap();
        std::fs::write(d.join("角色说明.md"), "r").unwrap();
        std::fs::remove_file(d.join(".claude/skills/x/SKILL.md")).unwrap();
        let b = marks(d, &watch);
        assert_eq!(diff(Some(&a), &b), [".claude/skills/x/SKILL.md 被删了", "巡检清单.md 被改了", "多了 角色说明.md"]);
    }
}
