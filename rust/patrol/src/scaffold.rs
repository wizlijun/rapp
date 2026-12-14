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
        assert!(core.contains("东家的习惯") && core.contains("先写进 ASK.md") && core.contains("重新登录"));
        // 范围: the section is there, under a comment that says what goes in it, and empty.
        assert!(core.contains("\n## 范围\n\n<!-- ") && core.find("## 范围") < core.find("## 东家的习惯"), "{core}");
        assert_eq!(crate::scope::section(&core), None);
        assert!(read("LESSONS.md").contains("30 条"));
        let dispatch = include_str!("../../../integrations/host/rapp-host-dispatch.md");
        assert!(dispatch.contains("怎样算做完") && dispatch.contains("看证据"));
    }

    /// The seeds are in the format the patrol reads: no open ask in ASK.md, and STATUS.md has the lines it fills in
    /// and reports.
    #[test]
    fn templates_parse_as_the_patrol_reads_them() {
        let t = tempfile::tempdir().unwrap();
        scaffold(t.path()).unwrap();
        let read = |n: &str| std::fs::read_to_string(t.path().join(n)).unwrap();
        assert!(crate::decide::parse(&read("ASK.md")).is_empty());
        // The example item, written as the template says, is one open ask.
        let asked = format!("{}- [ ] 2026-12-11 要不要重启（建议：重启）\n", read("ASK.md"));
        let items = crate::decide::parse(&asked);
        assert_eq!((items.len(), items[0].done), (1, false));

        let status = t.path().join("STATUS.md");
        assert!(crate::round::first_task(&read("STATUS.md")).is_some());
        crate::round::set_patrol_time(&status, "2026-12-11 09:15 JST").unwrap();
        let after = read("STATUS.md");
        assert!(after.contains("\n- 最近一次巡检：2026-12-11 09:15 JST\n- 手上的事：\n  1. "), "{after}");

        // 东家的习惯: the examples are in a comment, not rules of the list.
        let core = read("CORE.md");
        let mut inside = false;
        for line in core.lines() {
            inside = (inside || line.starts_with("<!--")) && !line.starts_with("-->");
            if ["- Always", "- Never", "- Prefer"].iter().any(|p| line.starts_with(p)) {
                assert!(inside, "{line}");
            }
        }
    }
}
