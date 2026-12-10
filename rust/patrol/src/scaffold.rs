//! The eight documents a new Host starts with: seed text in Chinese, written only where neither the new name nor the
//! old Chinese name is already in the directory.

use crate::names::DOCS;
use crate::store::write_atomic;
use std::path::{Path, PathBuf};

const TEMPLATES: [&str; 8] = [
    include_str!("../../../integrations/host/docs/MISSION.md"),
    include_str!("../../../integrations/host/docs/CORE.md"),
    include_str!("../../../integrations/host/docs/SOUL.md"),
    include_str!("../../../integrations/host/docs/PATROL.md"),
    include_str!("../../../integrations/host/docs/ASK.md"),
    include_str!("../../../integrations/host/docs/STATUS.md"),
    include_str!("../../../integrations/host/docs/LESSONS.md"),
    include_str!("../../../integrations/host/docs/RECORD.md"),
];

/// Writes the documents `dir` lacks (by new or old name); returns the files written.
pub fn scaffold(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut done = Vec::new();
    for ((new, old), text) in DOCS.iter().zip(TEMPLATES) {
        if dir.join(new).exists() || dir.join(old).exists() {
            continue;
        }
        let path = dir.join(new);
        write_atomic(&path, text.as_bytes())?;
        done.push(path);
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffold_writes_missing_only() {
        let t = tempfile::tempdir().unwrap();
        let w = scaffold(t.path()).unwrap();
        assert_eq!(w.len(), 8);
        for (new, _) in DOCS {
            let s = std::fs::read_to_string(t.path().join(new)).unwrap();
            assert!(s.starts_with("# "), "{new}");
        }

        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("脾气.md"), "旧").unwrap();
        std::fs::write(t.path().join("CORE.md"), "我的").unwrap();
        let w = scaffold(t.path()).unwrap();
        assert_eq!(w.len(), 6);
        assert!(!t.path().join("SOUL.md").exists());
        assert!(!w.contains(&t.path().join("CORE.md")));
        assert_eq!(std::fs::read_to_string(t.path().join("CORE.md")).unwrap(), "我的");
    }

    #[test]
    fn templates_carry_the_rules() {
        let t = tempfile::tempdir().unwrap();
        scaffold(t.path()).unwrap();
        let read = |n: &str| std::fs::read_to_string(t.path().join(n)).unwrap();
        let core = read("CORE.md");
        assert!(core.contains("东家的习惯") && core.contains("先写进 ASK.md"));
        assert!(read("LESSONS.md").contains("30 条"));
        let dispatch = include_str!("../../../integrations/host/rapp-host-dispatch.md");
        assert!(dispatch.contains("怎样算做完") && dispatch.contains("看证据"));
    }
}
