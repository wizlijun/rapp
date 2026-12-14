//! Repo root, origin address and project picking for `rapp ctx`; the local record is in `rapp-ctx`.
use crate::ctx_table::has_password;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub use rapp_ctx::local::{load_local, save_local, Here};

/// This device's id: `id` in `<local>/service.json`, written by the service on its first run.
pub fn own_device_id(local: &Path) -> Option<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(local.join("service.json")).ok()?).ok()?;
    match &v["id"] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// The first directory from `from` upwards that holds `.git` (a directory or a file).
pub fn repo_root(from: &Path) -> Option<PathBuf> {
    from.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf)
}

#[derive(Debug, PartialEq)]
pub enum Origin {
    Url(String),
    HasPassword,
    None,
}

/// Reads the `origin` url from the repo's config. Only reads files, never runs git.
/// A `.git` file is followed through `gitdir:` and `commondir` to the common directory.
pub fn origin(repo: &Path) -> Origin {
    let Some(common) = common_dir(repo) else { return Origin::None };
    let Ok(text) = std::fs::read_to_string(common.join("config")) else { return Origin::None };
    match origin_url(&text) {
        Some(u) if has_password(&u) => Origin::HasPassword,
        Some(u) if !u.is_empty() => Origin::Url(u),
        _ => Origin::None,
    }
}

/// The repo's own git directory: `.git`, or where the `.git` file points.
fn git_dir(repo: &Path) -> Option<PathBuf> {
    let dot = repo.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let line = text.lines().find_map(|l| l.trim().strip_prefix("gitdir:"))?.trim();
    // An absolute path replaces the base.
    (!line.is_empty()).then(|| repo.join(line))
}

/// A worktree made by `git worktree add`: `.git` is a file and there is a `commondir`. A submodule has none.
pub fn linked_worktree(repo: &Path) -> bool {
    repo.join(".git").is_file() && git_dir(repo).is_some_and(|g| g.join("commondir").is_file())
}

/// The git directory all worktrees of a repo share.
pub fn common_dir(repo: &Path) -> Option<PathBuf> {
    let gitdir = git_dir(repo)?;
    match std::fs::read_to_string(gitdir.join("commondir")) {
        Ok(c) if !c.trim().is_empty() => Some(gitdir.join(c.trim())),
        _ => Some(gitdir),
    }
}

/// The first `url` in the `[remote "origin"]` section. No include, no insteadOf.
fn origin_url(text: &str) -> Option<String> {
    let mut inside = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(h) = line.strip_prefix('[') {
            let Some(h) = h.strip_suffix(']') else { inside = false; continue };
            let mut it = h.trim().splitn(2, char::is_whitespace);
            let name = it.next().unwrap_or("");
            let sub = it.next().map(str::trim);
            inside = name.eq_ignore_ascii_case("remote") && sub == Some("\"origin\"");
            continue;
        }
        if !inside {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim().eq_ignore_ascii_case("url") {
            return Some(config_value(v));
        }
    }
    None
}

fn config_value(v: &str) -> String {
    let v = v.trim();
    if let Some(rest) = v.strip_prefix('"') {
        return rest.split('"').next().unwrap_or("").to_string();
    }
    let end = v.find(" #").into_iter().chain(v.find(" ;")).min().unwrap_or(v.len());
    v[..end].trim().to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub id: String,
    pub name: String,
}

/// The projects in either shape the app writes; None for any other shape.
/// - The center service's document (gui/lib/state/keyed_doc.dart): `{"items":{"p:<id>":{"at","v":{"id","name",..}}},"order":[key..]}`,
///   in `order`, then any not in it by key.
/// - `shared/workspace.json` of versions up to 0.15.147: `{"projects":[{"id","name",..}]}`.
pub fn projects_from(workspace: &Value) -> Option<Vec<Project>> {
    let read = |p: &Value| Some(Project { id: p.get("id")?.as_str()?.into(), name: p.get("name")?.as_str()?.into() });
    if let Some(items) = workspace.get("items").and_then(Value::as_object) {
        let order: Vec<&str> = workspace.get("order").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let mut keys: Vec<&String> = items.keys().filter(|k| k.starts_with("p:")).collect();
        keys.sort_by_key(|k| (order.iter().position(|o| o == k).unwrap_or(usize::MAX), *k));
        return Some(keys.into_iter().filter_map(|k| read(items[k].get("v")?)).collect());
    }
    Some(workspace.get("projects")?.as_array()?.iter().filter_map(read).collect())
}

#[derive(Debug, PartialEq)]
pub enum Pick {
    None,
    /// Several matches, each as "name (first 8 chars of id)".
    Many(Vec<String>),
}

/// Exact name first; otherwise an id prefix of at least 4 characters.
pub fn pick<'a>(all: &'a [Project], word: &str) -> Result<&'a Project, Pick> {
    let mut hits: Vec<&Project> = all.iter().filter(|p| p.name == word).collect();
    if hits.is_empty() && word.chars().count() >= 4 {
        hits = all.iter().filter(|p| p.id.starts_with(word)).collect();
    }
    match hits.as_slice() {
        [] => Err(Pick::None),
        [one] => Ok(one),
        many => Err(Pick::Many(
            many.iter().map(|p| format!("{} ({})", p.name, p.id.chars().take(8).collect::<String>())).collect(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn repo(dir: &Path, config: &str) {
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git/config"), config).unwrap();
    }
    const CFG: &str = "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = git@x:up/up.git\n[remote \"origin\"]\n\turl = git@github.com:acme/hemory-vault.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";

    #[test]
    fn finds_root_from_a_subdir() {
        let t = tempfile::tempdir().unwrap();
        repo(t.path(), CFG);
        fs::create_dir_all(t.path().join("a/b")).unwrap();
        assert_eq!(repo_root(&t.path().join("a/b")), Some(t.path().to_path_buf()));
        assert_eq!(repo_root(Path::new("/")), None);
    }
    #[test]
    fn reads_origin_not_upstream() {
        let t = tempfile::tempdir().unwrap();
        repo(t.path(), CFG);
        assert_eq!(origin(t.path()), Origin::Url("git@github.com:acme/hemory-vault.git".into()));
    }
    #[test]
    fn origin_with_password_is_flagged() {
        let t = tempfile::tempdir().unwrap();
        repo(t.path(), "[remote \"origin\"]\n\turl = https://bruce:ghp_x@github.com/a/b.git\n");
        assert_eq!(origin(t.path()), Origin::HasPassword);
    }
    #[test]
    fn origin_with_only_a_token_is_flagged() {
        let t = tempfile::tempdir().unwrap();
        repo(t.path(), "[remote \"origin\"]\n\turl = https://ghp_x1@github.com/a/b.git\n");
        assert_eq!(origin(t.path()), Origin::HasPassword);
        repo(t.path(), "[remote \"origin\"]\n\turl = https://org@dev.azure.com/x\n");
        assert_eq!(origin(t.path()), Origin::Url("https://org@dev.azure.com/x".into()));
    }
    #[test]
    fn no_origin() {
        let t = tempfile::tempdir().unwrap();
        repo(t.path(), "[core]\n");
        assert_eq!(origin(t.path()), Origin::None);
    }
    #[test]
    fn config_syntax_variants() {
        let t = tempfile::tempdir().unwrap();
        repo(t.path(), "# c\r\n[Remote \"origin\"]\r\n; c\r\n  URL=\"git@h:a/b.git\"\r\n\turl = git@h:other.git\r\n");
        assert_eq!(origin(t.path()), Origin::Url("git@h:a/b.git".into()));
        repo(t.path(), "[remote \"Origin\"]\n\turl = git@h:a/b.git\n");
        assert_eq!(origin(t.path()), Origin::None);
    }
    #[test]
    fn worktree_reads_the_common_config() {
        let t = tempfile::tempdir().unwrap();
        let main = t.path().join("main");
        repo(&main, CFG);
        let meta = main.join(".git/worktrees/wt");
        fs::create_dir_all(&meta).unwrap();
        fs::write(meta.join("commondir"), "../..\n").unwrap();
        let wt = t.path().join("wt");
        fs::create_dir_all(wt.join("sub")).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        assert_eq!(repo_root(&wt.join("sub")), Some(wt.clone()));
        assert_eq!(origin(&wt), Origin::Url("git@github.com:acme/hemory-vault.git".into()));
    }
    #[test]
    fn only_a_linked_worktree_is_called_one() {
        let t = tempfile::tempdir().unwrap();
        let (main, wt) = (t.path().join("main"), t.path().join("wt"));
        repo(&main, CFG);
        let meta = main.join(".git/worktrees/wt");
        fs::create_dir_all(&meta).unwrap();
        fs::create_dir_all(&wt).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        assert!(!linked_worktree(&wt)); // no commondir, like a submodule
        fs::write(meta.join("commondir"), "../..\n").unwrap();
        assert!(linked_worktree(&wt) && !linked_worktree(&main) && !linked_worktree(t.path()));
    }
    #[test]
    fn relative_gitdir_without_commondir() {
        let t = tempfile::tempdir().unwrap();
        let sm = t.path().join("sm");
        fs::create_dir_all(sm.join("mods/x")).unwrap();
        fs::write(sm.join("mods/x/config"), CFG).unwrap();
        fs::write(sm.join(".git"), "gitdir: mods/x\n").unwrap();
        assert!(!linked_worktree(&sm));
        assert_eq!(origin(&sm), Origin::Url("git@github.com:acme/hemory-vault.git".into()));
    }
    #[test]
    fn own_device_id_comes_from_service_json() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(own_device_id(t.path()), None);
        fs::write(t.path().join("service.json"), r#"{"id":"123456789","secret":"s"}"#).unwrap();
        assert_eq!(own_device_id(t.path()).as_deref(), Some("123456789"));
        fs::write(t.path().join("service.json"), r#"{"id":250068177}"#).unwrap();
        assert_eq!(own_device_id(t.path()).as_deref(), Some("250068177"));
        fs::write(t.path().join("service.json"), r#"{"id":""}"#).unwrap();
        assert_eq!(own_device_id(t.path()), None);
    }
    #[test]
    fn picks_by_name_then_id_prefix() {
        let all = projects_from(&json!({"projects":[{"id":"aaaa1111bbbb","name":"hemory"},{"id":"aaaa2222cccc","name":"rapp"},{"id":"dddd","name":"rapp"}]})).unwrap();
        assert_eq!(pick(&all, "hemory").unwrap().id, "aaaa1111bbbb");
        assert_eq!(pick(&all, "aaaa2").unwrap().name, "rapp");
        assert_eq!(pick(&all, "nope"), Err(Pick::None));
        assert_eq!(pick(&all, "aaa"), Err(Pick::None)); // prefix shorter than 4
        assert!(matches!(pick(&all, "rapp"), Err(Pick::Many(v)) if v.len() == 2));
        assert!(matches!(pick(&all, "aaaa"), Err(Pick::Many(v)) if v.len() == 2));
        assert_eq!(projects_from(&json!({"x":1})), None);
    }
}
