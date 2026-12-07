//! `rapp ctx init|here|ls`: where a project's context lives. The entries are in CONTEXT.md in a git repo;
//! rapp only records which repo and which local directory.

use crate::ctx_store::{load_local, origin, pick, projects_from, repo_root, save_local, Here, Origin, Pick, Project};
use crate::ctx_table::{has_password, template};
use crate::out::Out;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum What {
    Init { with: Vec<String> },
    Here { project: String, dir: Option<String>, repo: Option<String>, replace: bool },
    Ls { project: Option<String>, all: bool },
}

/// A word safe to show in a usage error: an address with a password is not echoed.
fn shown(w: &str) -> String {
    if has_password(w) { "（带口令的地址）".into() } else { w.to_string() }
}

/// The value after an option; one that looks like another option is a missing value.
fn value<'a>(it: &mut std::slice::Iter<'a, String>, opt: &str) -> Result<&'a String, String> {
    match it.next() {
        Some(v) if !v.starts_with("--") => Ok(v),
        _ => Err(format!("{opt} 后面要写值")),
    }
}

/// `--with` names: split on ',' and '，', trimmed, empty pieces dropped.
fn names(v: &str) -> Result<Vec<String>, String> {
    let list: Vec<String> =
        v.split([',', '，']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
    if list.is_empty() { Err("--with 后面要写名字".into()) } else { Ok(list) }
}

/// `ctx init|here|ls …`; the bool is `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (sub, rest) = args.split_first().ok_or("要写 init、here 或 ls")?;
    let mut json = false;
    let mut words: Vec<&String> = vec![];
    let (mut with, mut repo, mut replace, mut all) = (None, None, false, false);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match (sub.as_str(), a.as_str()) {
            (_, "--json") => json = true,
            ("init", "--with") => with = Some(names(value(&mut it, "--with")?)?),
            ("here", "--repo") => repo = Some(value(&mut it, "--repo")?.clone()),
            ("here", "--replace") => replace = true,
            ("ls", "--all") => all = true,
            (_, o) if o.starts_with("--") => return Err(format!("不认识的选项：{}", shown(o))),
            _ => words.push(a),
        }
    }
    let extra = |from: usize| match words.get(from) {
        Some(w) => Err(format!("多写了：{}", shown(w))),
        None => Ok(()),
    };
    let what = match sub.as_str() {
        "init" => {
            extra(0)?;
            What::Init { with: with.unwrap_or_default() }
        }
        "here" => {
            let project = words.first().ok_or("要写项目")?.to_string();
            extra(2)?;
            What::Here { project, dir: words.get(1).map(|d| d.to_string()), repo, replace }
        }
        "ls" => {
            extra(1)?;
            if all && !words.is_empty() {
                return Err("写了项目就不能再用 --all".into());
            }
            What::Ls { project: words.first().map(|p| p.to_string()), all }
        }
        other => return Err(format!("不认识的命令：ctx {}", shown(other))),
    };
    Ok((what, json))
}

#[derive(Debug, PartialEq)]
pub enum InitErr {
    NotARepo,
    Exists(PathBuf),
    UnknownPreset(String),
    Io(String),
}

/// All of `init`, without the process or the terminal: Ok is the file written. Never overwrites.
pub fn init_at(cwd: &Path, with: &[String]) -> Result<PathBuf, InitErr> {
    let root = repo_root(cwd).ok_or(InitErr::NotARepo)?;
    let text = template(with).map_err(InitErr::UnknownPreset)?;
    let file = root.join("CONTEXT.md");
    // create_new does not follow a symlink, so a dangling one counts as existing too.
    let mut f = OpenOptions::new().write(true).create_new(true).open(&file).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists { InitErr::Exists(file.clone()) } else { InitErr::Io(e.to_string()) }
    })?;
    if let Err(e) = f.write_all(text.as_bytes()).and_then(|_| f.flush()) {
        drop(f);
        let _ = std::fs::remove_file(&file);
        return Err(InitErr::Io(e.to_string()));
    }
    Ok(file)
}

/// The error code and the line `init` prints for a failure; an address with a password is never echoed.
pub fn init_message(e: &InitErr) -> (&'static str, String) {
    match e {
        InitErr::NotARepo => ("failed", "要在 git 仓库里运行".into()),
        InitErr::Exists(f) => ("failed", format!("已经有了：{}", f.display())),
        InitErr::UnknownPreset(w) => {
            let all: Vec<&str> = crate::ctx_table::PRESETS.iter().map(|p| p.0).collect();
            ("usage", format!("没有叫 {} 的预设。可用：{}", crate::say::plain(&shown(w)), all.join("、")))
        }
        InitErr::Io(e) => ("failed", format!("没写成：{}", crate::say::plain(e))),
    }
}

/// Project id to repo address from the `context` document's data. Malformed entries and
/// addresses carrying a password are skipped.
pub fn context_from(data: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(projects) = data.get("projects").and_then(Value::as_object) else { return out };
    for (id, e) in projects {
        if let Some(repo) = e.get("repo").and_then(Value::as_str).filter(|r| !r.is_empty() && !has_password(r)) {
            out.insert(id.clone(), repo.to_string());
        }
    }
    out
}

/// The project table: the center service's `workspace` document when it can be read and is an
/// object, otherwise `<root>/shared/workspace.json`.
pub(crate) async fn projects(root: &Path, center: Option<&str>) -> Vec<Project> {
    if let Some(url) = center {
        if let Ok((_, data)) = crate::center::get_doc(url, "workspace").await {
            if data.is_object() {
                return projects_from(&data);
            }
        }
    }
    let file = rapp_net::config::shared(root).join("workspace.json");
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| projects_from(&v))
        .unwrap_or_default()
}

/// The lines for a project word that did not name exactly one project. An address with a
/// password in the word is not echoed.
pub fn not_picked(all: &[Project], word: &str, why: &Pick) -> String {
    let word = crate::say::plain(&shown(word));
    let list = |items: Vec<String>| items.iter().map(|i| format!("  {}", crate::say::plain(i))).collect::<Vec<_>>().join("\n");
    match why {
        Pick::Many(names) => format!("{word} 对上了不止一个项目，写全一点：\n{}", list(names.clone())),
        Pick::None if all.is_empty() => format!("没有叫 {word} 的项目。还没有项目。"),
        Pick::None => {
            let names = all.iter().map(|p| format!("{} ({})", p.name, p.id.chars().take(8).collect::<String>())).collect();
            format!("没有叫 {word} 的项目。现有的项目：\n{}", list(names))
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct HerePlan {
    /// The repo root, not the directory that was given.
    pub dir: PathBuf,
    pub repo: String,
    pub write_center: bool,
}

#[derive(Debug, PartialEq)]
pub enum HereErr {
    NotARepo,
    NoOrigin,
    PasswordInRepo,
    Differs { center: String, here: String },
}

/// What `here` does, before any reading or writing of the center service. `center_repo` is the
/// address the center service has for this project now (None: none, or unknown).
pub fn here_plan(dir: &Path, repo_flag: Option<&str>, replace: bool, center_repo: Option<&str>) -> Result<HerePlan, HereErr> {
    let root = repo_root(dir).ok_or(HereErr::NotARepo)?;
    let repo = match repo_flag {
        Some(r) if has_password(r) => return Err(HereErr::PasswordInRepo),
        Some(r) => r.to_string(),
        None => match origin(&root) {
            Origin::Url(u) => u,
            Origin::HasPassword => return Err(HereErr::PasswordInRepo),
            Origin::None => return Err(HereErr::NoOrigin),
        },
    };
    let write_center = match center_repo {
        Some(c) if c == repo => false,
        Some(c) if !replace => return Err(HereErr::Differs { center: c.to_string(), here: repo }),
        _ => true,
    };
    Ok(HerePlan { dir: root, repo, write_center })
}

/// The error code and the text `here` prints for a refusal; never an address with a password.
pub fn here_message(e: &HereErr) -> (&'static str, String) {
    let line = match e {
        HereErr::NotARepo => "要在 git 仓库里运行，或者给一个仓库里的目录".to_string(),
        HereErr::NoOrigin => "读不到这个仓库的 origin 地址。用 --repo <地址> 告诉我".to_string(),
        HereErr::PasswordInRepo => "仓库地址里带着口令，没有记。用 --repo <地址> 给一个不带口令的".to_string(),
        HereErr::Differs { center, here } => {
            let (c, h) = (crate::say::plain(center), crate::say::plain(here));
            format!(
                "中心服务上记的仓库不是这个。\n  中心服务  {c}\n  这里      {h}\n什么都没有改。\n换成这里的：加 --replace\n两个其实是同一个仓库（比如 https 和 ssh 的写法不同）：加 --repo {c}"
            )
        }
    };
    ("failed", line)
}

/// `given` relative to `cwd` (or `cwd` itself), absolute with `.` and `..` removed. No symlinks
/// are resolved, so the user's own spelling stays.
pub fn absolute(cwd: &Path, given: Option<&str>) -> PathBuf {
    let joined = given.map_or_else(|| cwd.to_path_buf(), |g| cwd.join(g));
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `doc` with this project's `repo` set; every other project and unknown field stays. A null or
/// non-object document starts as `{"v":1,"projects":{}}`. Without `replace`, a clean address
/// already there that differs is refused: Err holds it.
pub fn change_context(doc: Value, id: &str, repo: &str, replace: bool) -> Result<Value, String> {
    let mut doc = if doc.is_object() { doc } else { json!({"v": 1, "projects": {}}) };
    let existing = context_from(&doc).remove(id);
    if let Some(e) = existing.filter(|e| e != repo && !replace) {
        return Err(e);
    }
    if !doc.get("projects").is_some_and(Value::is_object) {
        doc["projects"] = json!({});
    }
    let slot = &mut doc["projects"][id];
    if !slot.is_object() {
        *slot = json!({});
    }
    slot["repo"] = json!(repo);
    Ok(doc)
}

#[derive(Debug, PartialEq)]
pub enum CenterErr {
    /// Another device wrote this address in between.
    Differs(String),
    Unreachable,
}

/// Writes this project's repo into the center service's `context` document.
pub(crate) async fn write_center(url: &str, id: &str, repo: &str, replace: bool, now: u64) -> Result<(), CenterErr> {
    let refused = std::cell::RefCell::new(None);
    let change = |doc: Value| match change_context(doc.clone(), id, repo, replace) {
        Ok(next) => next,
        Err(theirs) => {
            *refused.borrow_mut() = Some(theirs);
            doc
        }
    };
    let done = crate::center::edit_doc(url, "context", now, &change).await;
    if let Some(theirs) = refused.into_inner() {
        return Err(CenterErr::Differs(theirs));
    }
    done.map_err(|_| CenterErr::Unreachable)
}

async fn here(out: Out, project: String, dir: Option<String>, repo: Option<String>, replace: bool) -> ! {
    let repo = match repo.as_deref().map(str::trim) {
        Some("") => out.fail("usage", "--repo 后面要写地址", None),
        other => other.map(str::to_string),
    };
    let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
    let dir = absolute(&cwd, dir.as_deref());
    if !dir.is_dir() {
        out.fail("failed", &format!("没有这个目录：{}", crate::say::plain(&dir.display().to_string())), None);
    }
    let root = rapp_net::config::home();
    let mut center = crate::center::url().await;
    let all = projects(&root, center.as_deref()).await;
    let picked = pick(&all, &project).unwrap_or_else(|why| out.fail("failed", &not_picked(&all, &project, &why), None)).clone();
    let mut center_repo = None;
    if let Some(url) = &center {
        match crate::center::get_doc(url, "context").await {
            Ok((_, data)) => center_repo = context_from(&data).remove(&picked.id),
            Err(_) => center = None,
        }
    }
    let plan = here_plan(&dir, repo.as_deref(), replace, center_repo.as_deref()).unwrap_or_else(|e| {
        let (code, line) = here_message(&e);
        out.fail(code, &line, None)
    });
    if let (true, Some(url)) = (plan.write_center, &center) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        match write_center(url, &picked.id, &plan.repo, replace, now).await {
            Ok(()) => {}
            Err(CenterErr::Differs(theirs)) => {
                let (code, line) = here_message(&HereErr::Differs { center: theirs, here: plan.repo.clone() });
                out.fail(code, &line, None)
            }
            Err(CenterErr::Unreachable) => center = None,
        }
    }
    let dir_text = plan.dir.display().to_string();
    let mut table = load_local(&root);
    table.insert(picked.id.clone(), Here { dir: dir_text.clone(), repo: plan.repo.clone() });
    if let Err(e) = save_local(&root, &table) {
        out.fail("failed", &format!("没写成：{}", crate::say::plain(&e.to_string())), None);
    }
    let mut text = format!(
        "{}\n上下文仓库  {}\n本机目录    {}",
        crate::say::plain(&picked.name),
        crate::say::plain(&plan.repo),
        crate::say::plain(&dir_text)
    );
    if center.is_none() {
        text.push_str("\n中心服务没连上，别的设备暂时看不到。连上后再运行同一条命令就好。");
    }
    out.ok(
        json!({"project": {"id": picked.id, "name": picked.name}, "repo": plan.repo, "dir": dir_text, "center": center.is_some()}),
        &text,
    )
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    match what {
        What::Init { with } => {
            let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
            match init_at(&cwd, &with) {
                Ok(f) => out.ok(
                    json!({"file": f.display().to_string()}),
                    &format!("已写好 {}\n下一步：rapp ctx here <项目>", f.display()),
                ),
                Err(e) => {
                    let (code, line) = init_message(&e);
                    out.fail(code, &line, None)
                }
            }
        }
        What::Here { project, dir, repo, replace } => here(out, project, dir, repo, replace).await,
        What::Ls { .. } => out.fail("failed", "还没做", None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::center::testsrv::*;
    use std::fs;

    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses_the_three() {
        assert_eq!(parse(&s(&["init"])), Ok((What::Init { with: vec![] }, false)));
        assert_eq!(parse(&s(&["init", "--with", "ones,plain"])), Ok((What::Init { with: s(&["ones", "plain"]) }, false)));
        assert_eq!(parse(&s(&["here", "hemory"])), Ok((What::Here { project: "hemory".into(), dir: None, repo: None, replace: false }, false)));
        assert_eq!(
            parse(&s(&["here", "hemory", "/x", "--repo", "git@h:a/b.git", "--replace"])),
            Ok((What::Here { project: "hemory".into(), dir: Some("/x".into()), repo: Some("git@h:a/b.git".into()), replace: true }, false))
        );
        assert_eq!(parse(&s(&["ls"])), Ok((What::Ls { project: None, all: false }, false)));
        assert_eq!(parse(&s(&["ls", "hemory", "--json"])), Ok((What::Ls { project: Some("hemory".into()), all: false }, true)));
        assert_eq!(parse(&s(&["ls", "--all"])), Ok((What::Ls { project: None, all: true }, false)));
    }

    #[test]
    fn refuses_bad_usage() {
        assert!(parse(&[]).is_err());
        assert!(parse(&s(&["here"])).is_err());
        assert!(parse(&s(&["ls", "a", "--all"])).is_err());
        assert!(parse(&s(&["ls", "--nope"])).is_err());
        assert!(parse(&s(&["init", "--with"])).is_err());
        assert!(parse(&s(&["push"])).is_err());
    }

    #[test]
    fn option_values_and_words_are_checked() {
        assert!(parse(&s(&["init", "--with", "--json"])).is_err());
        assert!(parse(&s(&["here", "p", "--repo", "--replace"])).is_err());
        assert!(parse(&s(&["init", "--with", " , ，"])).is_err());
        assert_eq!(parse(&s(&["init", "--with", "ones， plain,"])), Ok((What::Init { with: s(&["ones", "plain"]) }, false)));
        let e = parse(&s(&["ls", "a", "https://u:secret@h/x"])).unwrap_err();
        assert!(!e.contains("secret"), "{e}");
        let e = parse(&s(&["init", "https://u:secret@h/x"])).unwrap_err();
        assert!(!e.contains("secret"), "{e}");
    }

    #[test]
    fn init_writes_once_at_the_root() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(init_at(t.path(), &[]), Err(InitErr::NotARepo));
        fs::create_dir_all(t.path().join(".git")).unwrap();
        fs::create_dir_all(t.path().join("a/b")).unwrap();
        let f = init_at(&t.path().join("a/b"), &s(&["plain"])).unwrap();
        assert_eq!(f, t.path().join("CONTEXT.md"));
        let before = fs::read_to_string(&f).unwrap();
        assert!(crate::ctx_table::parse(&before).unwrap().entries.len() == 1);
        assert_eq!(init_at(t.path(), &[]), Err(InitErr::Exists(f.clone())));
        assert_eq!(fs::read_to_string(&f).unwrap(), before);
        assert_eq!(init_at(t.path(), &s(&["nope"])), Err(InitErr::UnknownPreset("nope".into())));
    }

    #[test]
    fn init_errors_do_not_echo_a_password() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join(".git")).unwrap();
        let e = init_at(t.path(), &s(&["https://u:secret@h/x"])).unwrap_err();
        let (code, line) = init_message(&e);
        assert_eq!(code, "usage");
        assert!(!line.contains("secret"), "{line}");
        let (code, line) = init_message(&InitErr::UnknownPreset("nope".into()));
        assert_eq!(code, "usage");
        assert!(line.contains("nope") && line.contains("linear"), "{line}");
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_symlink_counts_as_existing() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join(".git")).unwrap();
        let f = t.path().join("CONTEXT.md");
        std::os::unix::fs::symlink(t.path().join("nowhere"), &f).unwrap();
        assert_eq!(init_at(t.path(), &[]), Err(InitErr::Exists(f)));
        assert!(!t.path().join("nowhere").exists());
    }

    fn repo_with(t: &Path, url: &str) {
        fs::create_dir_all(t.join(".git")).unwrap();
        fs::write(t.join(".git/config"), format!("[remote \"origin\"]\n\turl = {url}\n")).unwrap();
    }

    #[test]
    fn here_plan_cases() {
        let t = tempfile::tempdir().unwrap();
        repo_with(t.path(), "git@h:a/v.git");
        let root = t.path().to_path_buf();
        fs::create_dir_all(root.join("sub")).unwrap();
        assert_eq!(here_plan(&root.join("sub"), None, false, None), Ok(HerePlan { dir: root.clone(), repo: "git@h:a/v.git".into(), write_center: true }));
        assert!(!here_plan(&root, None, false, Some("git@h:a/v.git")).unwrap().write_center);
        assert_eq!(
            here_plan(&root, None, false, Some("git@h:a/old.git")),
            Err(HereErr::Differs { center: "git@h:a/old.git".into(), here: "git@h:a/v.git".into() })
        );
        assert!(here_plan(&root, None, true, Some("git@h:a/old.git")).unwrap().write_center);
        assert_eq!(here_plan(&root, Some("git@h:a/x.git"), false, None).unwrap().repo, "git@h:a/x.git");
        assert_eq!(here_plan(&root, Some("https://u:p@h/x.git"), false, None), Err(HereErr::PasswordInRepo));
    }

    #[test]
    fn here_plan_refusals() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(here_plan(t.path(), None, false, None), Err(HereErr::NotARepo));
        repo_with(t.path(), "https://bruce:ghp_x@github.com/a/b.git");
        assert_eq!(here_plan(t.path(), None, false, None), Err(HereErr::PasswordInRepo));
        fs::write(t.path().join(".git/config"), "[core]\n").unwrap();
        assert_eq!(here_plan(t.path(), None, false, None), Err(HereErr::NoOrigin));
    }

    #[test]
    fn here_messages_never_carry_an_address_with_a_password() {
        let (code, line) = here_message(&HereErr::PasswordInRepo);
        assert_eq!(code, "failed");
        assert!(line.contains("--repo") && !line.contains("://"), "{line}");
        let (code, line) = here_message(&HereErr::Differs { center: "git@h:a/old.git".into(), here: "git@h:a/new.git".into() });
        assert_eq!(code, "failed");
        for want in ["git@h:a/old.git", "git@h:a/new.git", "--replace", "--repo git@h:a/old.git", "没有改"] {
            assert!(line.contains(want), "{want} in {line}");
        }
        assert_eq!(here_message(&HereErr::NotARepo).0, "failed");
        assert!(here_message(&HereErr::NoOrigin).1.contains("--repo"));
    }

    #[cfg(unix)]
    #[test]
    fn directories_are_made_absolute_and_tidy() {
        let cwd = Path::new("/a/b");
        assert_eq!(absolute(cwd, None), PathBuf::from("/a/b"));
        assert_eq!(absolute(cwd, Some("../c/./d")), PathBuf::from("/a/c/d"));
        assert_eq!(absolute(cwd, Some("/x/../y")), PathBuf::from("/y"));
        assert_eq!(absolute(cwd, Some("/..")), PathBuf::from("/"));
    }

    fn two() -> Vec<Project> {
        vec![
            Project { id: "abcd1234zz".into(), name: "hemory".into() },
            Project { id: "abcd9999zz".into(), name: "other".into() },
        ]
    }

    #[test]
    fn not_picked_lists_the_candidates() {
        let all = two();
        let l = not_picked(&all, "nope", &Pick::None);
        assert!(l.contains("nope") && l.contains("hemory (abcd1234)") && l.contains("other (abcd9999)"), "{l}");
        let many = match pick(&all, "abcd") { Err(p) => p, Ok(_) => panic!() };
        let l = not_picked(&all, "abcd", &many);
        assert!(l.contains("不止一个") && l.contains("hemory (abcd1234)") && l.contains("other (abcd9999)"), "{l}");
        let l = not_picked(&[], "x", &Pick::None);
        assert!(l.contains("还没有项目"), "{l}");
        let l = not_picked(&all, "https://u:secret@h/x", &Pick::None);
        assert!(!l.contains("secret"), "{l}");
    }

    #[test]
    fn context_from_reads_clean_entries_only() {
        let d = json!({"v":1,"projects":{
            "a":{"repo":"git@h:a/a.git"},
            "b":{"repo":"https://u:p@h/b.git"},
            "c":{"nope":1},
            "d":"x",
            "e":{"repo":"git@h:a/e.git","extra":true}}});
        let m = context_from(&d);
        assert_eq!(m.len(), 2);
        assert_eq!(m["a"], "git@h:a/a.git");
        assert_eq!(m["e"], "git@h:a/e.git");
        assert!(context_from(&Value::Null).is_empty());
        assert!(context_from(&json!({"projects":[1]})).is_empty());
    }

    #[test]
    fn change_context_sets_only_this_project() {
        let doc = json!({"v":1,"keep":7,"projects":{"other":{"repo":"r2","x":1},"mine":{"note":"n"}}});
        let out = change_context(doc, "mine", "r1", false).unwrap();
        assert_eq!(out, json!({"v":1,"keep":7,"projects":{"other":{"repo":"r2","x":1},"mine":{"note":"n","repo":"r1"}}}));
    }

    #[test]
    fn change_context_starts_from_nothing() {
        let want = json!({"v":1,"projects":{"mine":{"repo":"r1"}}});
        assert_eq!(change_context(Value::Null, "mine", "r1", false), Ok(want.clone()));
        assert_eq!(change_context(json!([1]), "mine", "r1", false), Ok(want));
    }

    #[test]
    fn change_context_refuses_an_address_written_in_between() {
        let doc = json!({"v":1,"projects":{"mine":{"repo":"r-other"}}});
        assert_eq!(change_context(doc.clone(), "mine", "r1", false), Err("r-other".to_string()));
        assert_eq!(change_context(doc.clone(), "mine", "r-other", false), Ok(doc.clone()));
        assert_eq!(change_context(doc, "mine", "r1", true).unwrap()["projects"]["mine"]["repo"], "r1");
        // An address with a password is not a clean one: it is overwritten.
        let bad = json!({"projects":{"mine":{"repo":"https://u:p@h/x"}}});
        assert_eq!(change_context(bad, "mine", "r1", false).unwrap()["projects"]["mine"]["repo"], "r1");
    }

    #[tokio::test]
    async fn projects_fall_back_to_the_local_file() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("shared")).unwrap();
        fs::write(t.path().join("shared/workspace.json"), r#"{"version":1,"projects":[{"id":"abcd1234","name":"hemory","members":[]}]}"#).unwrap();
        let all = projects(t.path(), None).await;
        assert_eq!(all, vec![Project { id: "abcd1234".into(), name: "hemory".into() }]);
    }

    #[tokio::test]
    async fn projects_prefer_the_center_and_fall_back_when_it_cannot_help() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("shared")).unwrap();
        fs::write(t.path().join("shared/workspace.json"), r#"{"projects":[{"id":"local0001","name":"local"}]}"#).unwrap();
        let (url, _) = serve(vec![ok_json(r#"{"at":3,"data":{"projects":[{"id":"center001","name":"center"}]}}"#)]).await;
        assert_eq!(projects(t.path(), Some(&url)).await, vec![Project { id: "center001".into(), name: "center".into() }]);
        let local = vec![Project { id: "local0001".into(), name: "local".into() }];
        let (url, _) = serve(vec![reply("500 Oops", "{}")]).await;
        assert_eq!(projects(t.path(), Some(&url)).await, local);
        let (url, _) = serve(vec![ok_json(r#"{"at":0,"data":null}"#)]).await;
        assert_eq!(projects(t.path(), Some(&url)).await, local);
    }

    #[tokio::test]
    async fn the_center_step_keeps_other_projects_after_a_conflict() {
        let (url, seen) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{}}}"#),
            conflict(r#"{"at":9,"data":{"v":1,"projects":{"other":{"repo":"r2"}}}}"#),
            no_content(),
        ])
        .await;
        assert_eq!(write_center(&url, "mine", "r1", false, 20).await, Ok(()));
        let last = body_of(&seen.lock().unwrap()[2]);
        assert_eq!(last["data"], json!({"v":1,"projects":{"mine":{"repo":"r1"},"other":{"repo":"r2"}}}));
    }

    #[tokio::test]
    async fn the_center_step_reports_an_address_written_in_between() {
        let (url, _) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{"mine":{"repo":"r-other"}}}}"#),
            no_content(),
        ])
        .await;
        assert_eq!(write_center(&url, "mine", "r1", false, 20).await, Err(CenterErr::Differs("r-other".into())));
        assert_eq!(write_center("http://127.0.0.1:1", "mine", "r1", false, 20).await, Err(CenterErr::Unreachable));
    }
}
