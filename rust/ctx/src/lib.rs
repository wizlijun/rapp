//! A project's context (context spec, canvas spec §7.4): the entry table in `CONTEXT.md` and
//! this device's record of where each project's repo is. Shared by the commands and the service.

pub mod local;
pub mod pm;
pub mod table;

use std::path::Path;

/// The canvas directory the entry table names (its `class: canvas` row), relative to the repo
/// root, without a leading `./` and ending in `/`. None when there is no `CONTEXT.md`, no such
/// row, or the row is not a `dir` or has no path.
pub fn canvas_dir(repo: &Path) -> Result<Option<String>, table::Bad> {
    let text = match std::fs::read_to_string(repo.join("CONTEXT.md")) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(table::Bad { line: 1, why: "CONTEXT.md 读不出来".into() }),
    };
    Ok(canvas_dir_in(&table::parse(&text)?))
}

/// The canvas directory a parsed entry table names, as `canvas_dir` gives it.
pub fn canvas_dir_in(t: &table::Table) -> Option<String> {
    let e = t.entries.iter().find(|e| e.class == Some(table::Class::Canvas) && e.kind == table::Kind::Dir)?;
    let mut w = e.where_.as_str();
    while let Some(rest) = w.strip_prefix("./") {
        w = rest;
    }
    if w.is_empty() || w == "." {
        return None;
    }
    Some(if w.ends_with('/') { w.to_string() } else { format!("{w}/") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_dir_reads_the_row() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(canvas_dir(t.path()), Ok(None));
        let file = t.path().join("CONTEXT.md");
        std::fs::write(&file, "---\nentries:\n  - use: 代码\n    kind: git\n    where: git@h:a/b.git\n  - use: 画布\n    class: canvas\n    kind: dir\n    where: ./canvas\n---\n").unwrap();
        assert_eq!(canvas_dir(t.path()), Ok(Some("canvas/".into())));
        std::fs::write(&file, "---\nentries:\n  - use: 画布\n    class: canvas\n    kind: dir\n    where: docs/canvas/\n---\n").unwrap();
        assert_eq!(canvas_dir(t.path()), Ok(Some("docs/canvas/".into())));
        std::fs::write(&file, "---\nentries:\n  - use: 记录\n    kind: dir\n    where: notes/\n---\n").unwrap();
        assert_eq!(canvas_dir(t.path()), Ok(None));
        std::fs::write(&file, "---\nentries:\n  - use: 画布\n    class: board\n    kind: dir\n    where: canvas/\n---\n").unwrap();
        assert_eq!(canvas_dir(t.path()).unwrap_err().line, 4);
    }
}
