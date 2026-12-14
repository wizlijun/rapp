//! The Host directory's file names: the English ones are the default, the Chinese ones are what older directories
//! still have (spec 2026-12-10-rapp-host-english-names-design.md §2, §4.2).

/// `(new, old)`, in the order of the spec's table.
pub const DOCS: [(&str, &str); 8] = [
    ("MISSION.md", "角色说明.md"),
    ("CORE.md", "责任清单.md"),
    ("SOUL.md", "脾气.md"),
    ("PATROL.md", "巡检清单.md"),
    ("ASK.md", "等你定.md"),
    ("STATUS.md", "现状.md"),
    ("LESSONS.md", "经验.md"),
    ("RECORD.md", "责任账.md"),
];

/// The patrol log, `(new, old)`.
pub const LOG: (&str, &str) = ("log/patrol.md", "实验/巡检日志.md");

/// The old name of the new name `new`, when it has one.
pub fn old_of(new: &str) -> Option<&'static str> {
    if new == LOG.0 {
        return Some(LOG.1);
    }
    DOCS.iter().find(|(n, _)| *n == new).map(|(_, o)| *o)
}

/// The name in use in `dir` of the document `(new, old)`: the new name, or the old one while only that is there. A link
/// to nothing is still the file in use (and refused when written), not a reason to take the old name.
pub fn in_use(dir: &std::path::Path, (new, old): (&'static str, &'static str)) -> &'static str {
    if std::fs::symlink_metadata(dir.join(new)).is_err() && dir.join(old).exists() {
        old
    } else {
        new
    }
}

/// The document `(new, old)` of `dir`: the name in use and its text, empty when there is no file.
pub fn read_in_use(dir: &std::path::Path, doc: (&'static str, &'static str)) -> Result<(&'static str, String), String> {
    let name = in_use(dir, doc);
    match std::fs::read(dir.join(name)) {
        Ok(b) => String::from_utf8(b).map(|t| (name, t)).map_err(|_| format!("{name} 不是 UTF-8 文字")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((name, String::new())),
        Err(e) => Err(format!("{name} 读不了：{e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_names_by_new_name() {
        assert_eq!(old_of("ASK.md"), Some("等你定.md"));
        assert_eq!(old_of("log/patrol.md"), Some("实验/巡检日志.md"));
        assert_eq!(old_of("CLAUDE.md"), None);
        assert_eq!(DOCS[0], ("MISSION.md", "角色说明.md"));
        assert_eq!(DOCS[7], ("RECORD.md", "责任账.md"));
    }
}
