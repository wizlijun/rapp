//! `rapp ctx init|here|ls`: where a project's context lives. The entries are in CONTEXT.md in a git repo;
//! rapp only records which repo and which local directory.

use crate::ctx_store::{load_local, origin, pick, projects_from, repo_root, save_local, Here, Origin, Pick, Project};
use crate::ctx_table::{has_password, kind_word, parse as parse_table, template, Bad, Entry, Kind, Table};
use crate::out::Out;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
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
    /// The reason the center service gave.
    Unreachable(String),
}

/// Writes this project's repo into the center service's `context` document.
pub(crate) async fn write_center(url: &str, id: &str, repo: &str, replace: bool, now: u64) -> Result<(), CenterErr> {
    let refused = std::cell::RefCell::new(None);
    let change = |doc: Value| match change_context(doc.clone(), id, repo, replace) {
        Ok(next) => {
            *refused.borrow_mut() = None;
            next
        }
        Err(theirs) => {
            *refused.borrow_mut() = Some(theirs);
            doc
        }
    };
    let done = crate::center::edit_doc(url, "context", now, &change).await;
    if let Some(theirs) = refused.into_inner() {
        return Err(CenterErr::Differs(theirs));
    }
    done.map_err(CenterErr::Unreachable)
}

/// What `ls` found for one project, or for the repo around the current directory.
#[derive(Debug, PartialEq)]
pub enum View {
    /// There is a local directory and the table was read. No `project`: the repo is bound to none.
    Table { project: Option<Project>, repo: String, dir: PathBuf, table: Table },
    /// The repo is known, but this device has no (or no longer a) local directory.
    NotHere { project: Project, repo: String },
    /// The repo is there, but has no CONTEXT.md.
    NoTable { project: Option<Project>, dir: PathBuf },
    /// CONTEXT.md is wrong.
    BadTable { dir: PathBuf, bad: Bad },
    /// The project has no context repo on record.
    Unbound { project: Project },
}

fn label(p: &Project) -> String {
    format!("{} ({})", p.name, p.id.chars().take(8).collect::<String>())
}

/// What to type after `rapp ctx here`: the name, or the id when the name has spaces.
fn ask_word(p: &Project) -> String {
    let w = if p.name.chars().any(char::is_whitespace) { &p.id } else { &p.name };
    crate::say::plain(w)
}

/// Both paths exist and are the same place once symlinks are resolved.
fn same_dir(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

fn read_view(project: Option<Project>, repo: String, dir: PathBuf) -> View {
    match std::fs::read_to_string(dir.join("CONTEXT.md")) {
        Ok(text) => match parse_table(&text) {
            Ok(table) => View::Table { project, repo, dir, table },
            Err(bad) => View::BadTable { dir, bad },
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => View::NoTable { project, dir },
        Err(_) => View::BadTable { dir, bad: Bad { line: 1, why: "读不了这个文件（没有权限，或者不是 UTF-8 文字）".into() } },
    }
}

/// One project's view. The center service's address wins over the local copy; when they differ the
/// project moved to another repo, so the old directory is not shown under the new address.
fn project_view(p: &Project, local: &BTreeMap<String, Here>, center: &BTreeMap<String, String>) -> View {
    let (here, theirs) = (local.get(&p.id), center.get(&p.id));
    let not_here = |repo: &str| View::NotHere { project: p.clone(), repo: repo.to_string() };
    match (here, theirs) {
        (None, None) => View::Unbound { project: p.clone() },
        (None, Some(c)) => not_here(c),
        (Some(h), Some(c)) if &h.repo != c => not_here(c),
        (Some(h), c) => {
            let repo = c.unwrap_or(&h.repo);
            let dir = PathBuf::from(&h.dir);
            if dir.is_dir() { read_view(Some(p.clone()), repo.clone(), dir) } else { not_here(repo) }
        }
    }
}

/// `word` is None: look from `cwd` upwards. `center` is the `context` document: project id to address.
pub fn view(word: Option<&str>, cwd: &Path, all: &[Project], local: &BTreeMap<String, Here>, center: &BTreeMap<String, String>) -> Result<View, Pick> {
    let Some(word) = word else {
        let root = repo_root(cwd).ok_or(Pick::None)?;
        let bound: Vec<&Project> =
            all.iter().filter(|p| local.get(&p.id).is_some_and(|h| same_dir(&root, Path::new(&h.dir)))).collect();
        return match bound.as_slice() {
            [] => {
                let repo = match origin(&root) {
                    Origin::Url(u) => u,
                    _ => String::new(),
                };
                Ok(read_view(None, repo, root))
            }
            [p] => Ok(project_view(p, local, center)),
            many => Err(Pick::Many(many.iter().map(|p| label(p)).collect())),
        };
    };
    Ok(project_view(pick(all, word)?, local, center))
}

/// The error code and the line for a view that is not a table.
fn failure(v: &View) -> Option<(&'static str, String)> {
    let plain = crate::say::plain;
    Some(match v {
        View::Table { .. } => return None,
        View::NotHere { project, repo } => (
            "not_here",
            format!(
                "{}\n上下文仓库  {}\n这台设备上还没有。\n拉下来以后，在仓库里运行：\n  rapp ctx here {}",
                plain(&project.name),
                plain(repo),
                ask_word(project)
            ),
        ),
        View::NoTable { project, dir } => {
            let head = project.as_ref().map(|p| format!("{}\n", plain(&p.name))).unwrap_or_default();
            ("no_table", format!("{head}这个仓库还没有入口表\n本机目录    {}\n在里面运行 rapp ctx init 写一份", plain(&dir.display().to_string())))
        }
        View::BadTable { dir, bad } => (
            "bad_table",
            format!(
                "入口表写得不对，什么都没有打印\n文件  {}\n第 {} 行：{}",
                plain(&dir.join("CONTEXT.md").display().to_string()),
                bad.line,
                plain(&bad.why)
            ),
        ),
        View::Unbound { project } => (
            "unbound",
            format!("{} 还没有上下文仓库\n在它的仓库里运行：rapp ctx here {}", plain(&project.name), ask_word(project)),
        ),
    })
}

struct Row<'a> {
    entry: &'a Entry,
    /// A dir entry's place inside the repo; None when its `where` is empty.
    path: Option<PathBuf>,
    exists: bool,
}

fn rows<'a>(dir: &Path, table: &'a Table) -> Vec<Row<'a>> {
    table
        .entries
        .iter()
        .map(|entry| {
            let path = (entry.kind == Kind::Dir && !entry.where_.is_empty()).then(|| absolute(dir, Some(&entry.where_)));
            let exists = path.as_ref().is_some_and(|p| p.is_dir());
            Row { entry, path, exists }
        })
        .collect()
}

fn table_text(project: &Option<Project>, repo: &str, dir: &Path, table: &Table) -> String {
    let plain = crate::say::plain;
    let mut out = match project {
        Some(p) => format!("{}\n", plain(&p.name)),
        None => "这个仓库还没有绑到项目上\n".to_string(),
    };
    if !repo.is_empty() {
        out.push_str(&format!("上下文仓库  {}\n", plain(repo)));
    }
    out.push_str(&format!("本机目录    {}\n\n", plain(&dir.display().to_string())));
    if table.entries.is_empty() {
        out.push_str("入口表是空的\n");
    } else {
        let mut grid = vec![vec!["用途".to_string(), "类型".into(), "在哪".into()]];
        for r in rows(dir, table) {
            let e = r.entry;
            let place = match (&r.path, e.where_.is_empty()) {
                (_, true) => "（还没填）".to_string(),
                (Some(p), _) => plain(&p.display().to_string()),
                (None, _) => plain(&e.where_),
            };
            let mut extra = vec![];
            if !e.note.is_empty() {
                extra.push(plain(&e.note));
            }
            if e.read_only {
                extra.push("只读".to_string());
            }
            if r.path.is_some() && !r.exists {
                extra.push("不在".to_string());
            }
            let mut row = vec![plain(&e.use_), kind_word(e.kind).to_string(), place];
            if !extra.is_empty() {
                row.push(extra.join("  "));
            }
            grid.push(row);
        }
        out.push_str(&crate::say::columns(&grid));
    }
    let notes: Vec<&str> = table.notes.trim_end().lines().collect();
    if !notes.is_empty() {
        out.push_str("\n约定\n");
        for l in notes.iter().take(40) {
            out.push_str(plain(&l.replace('\t', "  ")).trim_end());
            out.push('\n');
        }
        if notes.len() > 40 {
            out.push_str(&format!("还有 {} 行，见 CONTEXT.md\n", notes.len() - 40));
        }
    }
    out
}

/// The text for a view. A failure's text has no final newline and is what `json` calls `message`.
pub fn text(v: &View) -> String {
    match v {
        View::Table { project, repo, dir, table } => table_text(project, repo, dir, table),
        other => failure(other).map(|f| f.1).unwrap_or_default(),
    }
}

fn project_json(p: &Option<Project>) -> Value {
    p.as_ref().map_or(Value::Null, |p| json!({"id": p.id, "name": p.name}))
}

/// The view as JSON: the raw strings, not the terminal-safe text. Failures have `error` and `message`.
pub fn json(v: &View) -> Value {
    let message = failure(v).map(|f| f.1).unwrap_or_default();
    match v {
        View::Table { project, repo, dir, table } => {
            let entries: Vec<Value> = rows(dir, table)
                .iter()
                .map(|r| {
                    let e = r.entry;
                    let mut o = json!({"use": e.use_, "kind": kind_word(e.kind), "where": e.where_, "read-only": e.read_only, "note": e.note});
                    if e.kind == Kind::Dir {
                        o["path"] = r.path.as_ref().map_or(Value::Null, |p| json!(p.display().to_string()));
                        o["exists"] = json!(r.exists);
                    }
                    o
                })
                .collect();
            json!({"project": project_json(project), "repo": repo, "dir": dir.display().to_string(), "entries": entries, "notes": table.notes})
        }
        View::NotHere { project, repo } => json!({"error": "not_here", "message": message, "project": {"id": project.id, "name": project.name}, "repo": repo}),
        View::NoTable { project, dir } => json!({"error": "no_table", "message": message, "project": project_json(project), "dir": dir.display().to_string()}),
        View::BadTable { dir, bad } => json!({"error": "bad_table", "message": message, "dir": dir.display().to_string(), "line": bad.line}),
        View::Unbound { project } => json!({"error": "unbound", "message": message, "project": {"id": project.id, "name": project.name}}),
    }
}

/// `ls --all`: one view per project on record, and how many records belong to deleted projects.
pub struct All {
    pub views: Vec<View>,
    pub gone: usize,
}

pub fn all_output(all: &[Project], local: &BTreeMap<String, Here>, center: &BTreeMap<String, String>) -> All {
    let ids: BTreeSet<&String> = center.keys().chain(local.keys()).collect();
    let views = all.iter().filter(|p| ids.contains(&p.id)).map(|p| project_view(p, local, center)).collect();
    let gone = ids.iter().filter(|id| !all.iter().any(|p| &p.id == **id)).count();
    All { views, gone }
}

/// 0 when any table was printed, otherwise 8 when any project is not here, otherwise 1.
pub fn all_exit(a: &All) -> i32 {
    let any = |f: fn(&View) -> bool| a.views.iter().any(f);
    if any(|v| matches!(v, View::Table { .. })) {
        0
    } else if any(|v| matches!(v, View::NotHere { .. })) {
        8
    } else {
        1
    }
}

pub fn all_text(a: &All) -> String {
    let mut parts: Vec<String> = a.views.iter().map(|v| text(v).trim_end().to_string()).collect();
    if parts.is_empty() {
        parts.push("还没有项目记过上下文仓库。\n在项目的仓库里运行：rapp ctx here <项目>".into());
    }
    if a.gone > 0 {
        parts.push(format!("有 {} 条记录的项目已经不在了", a.gone));
    }
    parts.join("\n\n") + "\n"
}

pub fn all_json(a: &All) -> Value {
    let projects: Vec<Value> = a
        .views
        .iter()
        .map(|v| {
            let mut o = json(v);
            o["ok"] = json!(failure(v).is_none());
            o
        })
        .collect();
    let code = all_exit(a);
    let mut o = json!({"ok": code == 0, "projects": projects, "gone": a.gone});
    if code != 0 {
        let (error, message) = match (code, a.views.is_empty()) {
            (8, _) => ("not_here", "这台设备上还没有这些项目的上下文仓库"),
            (_, true) => ("failed", "还没有项目记过上下文仓库"),
            _ => ("failed", "没有哪个项目的入口表能读出来"),
        };
        o["error"] = json!(error);
        o["message"] = json!(message);
    }
    o
}

/// The lines for `ls` when the project word (or the current directory) named no single project.
pub fn ls_pick_message(word: Option<&str>, all: &[Project], why: &Pick) -> String {
    match (word, why) {
        (Some(w), why) => not_picked(all, w, why),
        (None, Pick::None) => "这里不在 git 仓库里。写一个项目名，或者用 --all 看全部。".to_string(),
        (None, Pick::Many(names)) => {
            let list: Vec<String> = names.iter().map(|n| format!("  {}", crate::say::plain(n))).collect();
            format!("这个仓库对上了不止一个项目，写一个项目名：\n{}", list.join("\n"))
        }
    }
}

/// The one extra line `here` prints when the center service was not updated; `why` is the reason
/// it gave (None: none in use).
pub fn unsynced_line(why: Option<&str>) -> String {
    match why.map(crate::say::plain) {
        None => "没有在用中心服务，别的设备暂时看不到。用上之后，再运行同一条命令就好。".into(),
        Some(w) if w.contains("太旧") => format!("{w}，别的设备暂时看不到。先升级中心服务，再运行同一条命令。"),
        Some(w) => format!("{w}，别的设备暂时看不到。好了之后再运行同一条命令就好。"),
    }
}

async fn ls(out: Out, project: Option<String>, all: bool) -> ! {
    let root = rapp_net::config::home();
    let url = crate::center::url().await;
    let known = projects(&root, url.as_deref()).await;
    let theirs = match &url {
        Some(u) => crate::center::get_doc(u, "context").await.map(|(_, d)| context_from(&d)).unwrap_or_default(),
        None => BTreeMap::new(),
    };
    let local = load_local(&root);
    if all {
        let a = all_output(&known, &local, &theirs);
        if out.json {
            println!("{}", all_json(&a));
        } else {
            print!("{}", all_text(&a));
        }
        let _ = std::io::stdout().flush();
        std::process::exit(all_exit(&a))
    }
    let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
    match view(project.as_deref(), &cwd, &known, &local, &theirs) {
        Err(why) => out.fail("failed", &ls_pick_message(project.as_deref(), &known, &why), None),
        Ok(v) => match failure(&v) {
            None => out.ok(json(&v), text(&v).trim_end()),
            Some((code, line)) => out.fail_with(code, &line, json(&v)),
        },
    }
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
    let mut why: Option<String> = None;
    let all = projects(&root, center.as_deref()).await;
    let picked = pick(&all, &project).unwrap_or_else(|why| out.fail("failed", &not_picked(&all, &project, &why), None)).clone();
    let mut center_repo = None;
    if let Some(url) = &center {
        match crate::center::get_doc(url, "context").await {
            Ok((_, data)) => center_repo = context_from(&data).remove(&picked.id),
            Err(e) => {
                center = None;
                why = Some(e);
            }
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
            Err(CenterErr::Unreachable(e)) => {
                center = None;
                why = Some(e);
            }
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
        text.push('\n');
        text.push_str(&unsynced_line(why.as_deref()));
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
        What::Ls { project, all } => ls(out, project, all).await,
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
    async fn a_refusal_is_dropped_when_the_retry_on_the_newer_copy_is_accepted() {
        let (url, seen) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{"mine":{"repo":"r-other"}}}}"#),
            conflict(r#"{"at":9,"data":{"v":1,"projects":{}}}"#),
            no_content(),
        ])
        .await;
        assert_eq!(write_center(&url, "mine", "r1", false, 20).await, Ok(()));
        assert_eq!(body_of(&seen.lock().unwrap()[2])["data"], json!({"v":1,"projects":{"mine":{"repo":"r1"}}}));
    }

    #[tokio::test]
    async fn the_center_step_reports_an_address_written_in_between() {
        let (url, _) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{"mine":{"repo":"r-other"}}}}"#),
            no_content(),
        ])
        .await;
        assert_eq!(write_center(&url, "mine", "r1", false, 20).await, Err(CenterErr::Differs("r-other".into())));
        assert!(matches!(write_center("http://127.0.0.1:1", "mine", "r1", false, 20).await, Err(CenterErr::Unreachable(why)) if why.contains("连不上")));
    }

    use crate::ctx_table::Table;

    fn world() -> (tempfile::TempDir, Vec<Project>, BTreeMap<String, Here>, BTreeMap<String, String>) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("hemory-vault");
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::create_dir_all(dir.join("notes")).unwrap();
        fs::create_dir_all(dir.join("deep/er")).unwrap();
        fs::write(dir.join("CONTEXT.md"), "---\nentries:\n  - use: 代码\n    kind: git\n    where: git@h:a/hemory.git\n  - use: 工单\n    kind: mcp\n    where: https://mcp.plain.com/mcp\n    read-only: true\n  - use: 记录\n    kind: dir\n    where: notes/\n  - use: 旧稿\n    kind: dir\n    where: old/\n  - use: 需求\n    kind: mcp\n    where:\n    note: ONES\n---\n约定一\n").unwrap();
        let all = vec![
            Project { id: "aaaa1111".into(), name: "hemory".into() },
            Project { id: "bbbb2222".into(), name: "rapp".into() },
            Project { id: "cccc3333".into(), name: "空".into() },
        ];
        let mut local = BTreeMap::new();
        local.insert("aaaa1111".into(), Here { dir: dir.display().to_string(), repo: "git@h:a/v.git".into() });
        let mut center = BTreeMap::new();
        center.insert("aaaa1111".into(), "git@h:a/v.git".into());
        center.insert("bbbb2222".into(), "git@h:a/rapp.git".into());
        (t, all, local, center)
    }

    #[test]
    fn by_name_and_from_a_subdir_are_the_same() {
        let (t, all, local, center) = world();
        let a = view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap();
        let b = view(None, &t.path().join("hemory-vault/deep/er"), &all, &local, &center).unwrap();
        assert_eq!(a, b);
        assert!(matches!(&a, View::Table { project: Some(p), table, .. } if p.name == "hemory" && table.entries.len() == 5));
    }

    #[test]
    fn known_repo_but_not_on_this_host() {
        let (_t, all, local, center) = world();
        assert_eq!(view(Some("rapp"), Path::new("/"), &all, &local, &center), Ok(View::NotHere { project: all[1].clone(), repo: "git@h:a/rapp.git".into() }));
        assert_eq!(view(Some("空"), Path::new("/"), &all, &local, &center), Ok(View::Unbound { project: all[2].clone() }));
        assert_eq!(view(Some("nope"), Path::new("/"), &all, &local, &center), Err(Pick::None));
    }

    #[test]
    fn a_project_moved_to_another_repo_is_not_here_under_the_new_address() {
        let (t, all, local, mut center) = world();
        center.insert("aaaa1111".into(), "git@h:a/new.git".into());
        let want = Ok(View::NotHere { project: all[0].clone(), repo: "git@h:a/new.git".into() });
        assert_eq!(view(Some("hemory"), Path::new("/"), &all, &local, &center), want);
        assert_eq!(view(None, &t.path().join("hemory-vault/deep"), &all, &local, &center), want);
    }

    #[test]
    fn center_off_still_works_from_the_local_copy() {
        let (_t, all, local, _) = world();
        assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &BTreeMap::new()), Ok(View::Table { repo, .. }) if repo == "git@h:a/v.git"));
    }

    #[test]
    fn local_dir_gone_is_not_here() {
        let (t, all, local, center) = world();
        fs::remove_dir_all(t.path().join("hemory-vault")).unwrap();
        assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &center), Ok(View::NotHere { repo, .. }) if repo == "git@h:a/v.git"));
        assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &BTreeMap::new()), Ok(View::NotHere { repo, .. }) if repo == "git@h:a/v.git"));
    }

    #[test]
    fn unbound_repo_with_a_table_still_prints() {
        let (t, all, _, center) = world();
        let dir = t.path().join("hemory-vault");
        assert!(matches!(view(None, &dir, &all, &BTreeMap::new(), &center), Ok(View::Table { project: None, repo, .. }) if repo.is_empty()));
        fs::write(dir.join(".git/config"), "[remote \"origin\"]\n\turl = git@h:a/o.git\n").unwrap();
        assert!(matches!(view(None, &dir, &all, &BTreeMap::new(), &center), Ok(View::Table { project: None, repo, .. }) if repo == "git@h:a/o.git"));
        fs::write(dir.join(".git/config"), "[remote \"origin\"]\n\turl = https://u:secret@h/o.git\n").unwrap();
        let v = view(None, &dir, &all, &BTreeMap::new(), &center).unwrap();
        assert!(matches!(&v, View::Table { repo, .. } if repo.is_empty()));
        assert!(!text(&v).contains("上下文仓库") && !text(&v).contains("secret"));
        assert_eq!(json(&v)["repo"], "");
        assert!(json(&v)["project"].is_null());
    }

    #[test]
    fn from_a_place_that_is_no_repo_or_two_projects() {
        let (t, mut all, mut local, center) = world();
        assert_eq!(view(None, t.path(), &all, &local, &center), Err(Pick::None));
        let dir = t.path().join("hemory-vault");
        local.insert("bbbb2222".into(), Here { dir: dir.display().to_string(), repo: "git@h:a/rapp.git".into() });
        // An id that is not in the project table does not count as bound.
        local.insert("zzzz9999".into(), Here { dir: dir.display().to_string(), repo: "r".into() });
        assert_eq!(view(None, &dir, &all, &local, &center), Err(Pick::Many(vec!["hemory (aaaa1111)".into(), "rapp (bbbb2222)".into()])));
        all.truncate(1);
        assert!(matches!(view(None, &dir, &all, &local, &center), Ok(View::Table { project: Some(_), .. })));
    }

    #[test]
    fn no_table_and_bad_table() {
        let (t, all, local, center) = world();
        let f = t.path().join("hemory-vault/CONTEXT.md");
        fs::write(&f, "---\nentries:\n  - use: a\n    kind: git\n    where: x\n    token: abc\n---\n").unwrap();
        assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &center), Ok(View::BadTable { bad, .. }) if bad.line == 6));
        fs::write(&f, [0xff, 0xfe, 0x00]).unwrap();
        assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &center), Ok(View::BadTable { bad, .. }) if bad.line == 1 && bad.why.contains("读不了")));
        fs::remove_file(&f).unwrap();
        assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &center), Ok(View::NoTable { project: Some(_), .. })));
        assert!(matches!(view(None, &t.path().join("hemory-vault"), &all, &BTreeMap::new(), &center), Ok(View::NoTable { project: None, .. })));
    }

    #[test]
    fn text_shape() {
        let (t, all, local, center) = world();
        let out = text(&view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap());
        let dir = t.path().join("hemory-vault");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "hemory");
        assert_eq!(lines[1], "上下文仓库  git@h:a/v.git");
        assert_eq!(lines[2], format!("本机目录    {}", dir.display()));
        assert_eq!(lines[3], "");
        assert!(lines[4].starts_with("用途") && lines[4].contains("类型") && lines[4].ends_with("在哪"));
        assert!(out.contains(&format!("{}", dir.join("notes").display())));
        assert!(!out.contains("notes/"));
        assert!(out.lines().any(|l| l.starts_with("旧稿") && l.ends_with("不在")));
        assert!(!out.lines().any(|l| l.starts_with("记录") && l.ends_with("不在")));
        assert!(out.lines().any(|l| l.starts_with("工单") && l.ends_with("只读")));
        assert!(out.lines().any(|l| l.starts_with("需求") && l.contains("（还没填）") && l.ends_with("ONES")));
        assert!(out.lines().all(|l| l == l.trim_end()), "{out}");
        assert!(out.ends_with("约定\n约定一\n"));
    }

    #[test]
    fn text_puts_note_then_read_only_then_missing() {
        let (t, ..) = world();
        let dir = t.path().to_path_buf();
        let e = Entry { use_: "a".into(), kind: Kind::Dir, where_: "gone/".into(), read_only: true, note: "n".into() };
        let out = text(&View::Table { project: None, repo: String::new(), dir, table: Table { entries: vec![e], notes: String::new() } });
        assert!(out.lines().any(|l| l.ends_with("n  只读  不在")), "{out}");
        assert!(!out.contains("约定"));
    }

    #[test]
    fn an_empty_table_says_so_in_one_line() {
        let v = View::Table { project: None, repo: String::new(), dir: "/d".into(), table: Table { entries: vec![], notes: String::new() } };
        let out = text(&v);
        assert!(out.contains("入口表是空的") && !out.contains("用途"), "{out}");
    }

    #[test]
    fn text_cuts_long_notes_at_40_lines() {
        let v = View::Table { project: None, repo: "r".into(), dir: "/d".into(), table: Table { entries: vec![], notes: (1..=45).map(|i| format!("第 {i} 行\n")).collect() } };
        let out = text(&v);
        assert!(out.contains("第 40 行\n") && !out.contains("第 41 行"));
        assert!(out.ends_with("还有 5 行，见 CONTEXT.md\n"));
        assert!(out.starts_with("这个仓库还没有绑到项目上\n"));
    }

    #[test]
    fn text_never_passes_terminal_escapes() {
        let e = Entry { use_: "a\x1b[31m".into(), kind: Kind::Mcp, where_: "x\x07".into(), read_only: false, note: "n\x1b]0;t\x07".into() };
        let v = View::Table { project: None, repo: "r".into(), dir: "/d".into(), table: Table { entries: vec![e], notes: "ok\x1b[2J\nline\u{9b}2\n".into() } };
        let out = text(&v);
        assert!(!out.chars().any(|c| c.is_control() && c != '\n'), "{out:?}");
        assert!(out.contains("ok[2J\nline2\n"), "{out:?}");
        assert_eq!(json(&v)["entries"][0]["use"], "a\x1b[31m");
    }

    #[test]
    fn not_here_says_the_next_step() {
        let out = text(&View::NotHere { project: Project { id: "bbbb2222".into(), name: "rapp".into() }, repo: "git@h:a/rapp.git".into() });
        assert!(out.contains("git@h:a/rapp.git"));
        assert!(out.contains("rapp ctx here rapp"));
    }

    #[test]
    fn the_other_failures_say_the_next_step() {
        let p = Project { id: "bbbb2222".into(), name: "rapp".into() };
        let out = text(&View::NoTable { project: None, dir: "/d".into() });
        assert!(out.contains("这个仓库还没有入口表") && out.contains("rapp ctx init"), "{out}");
        let out = text(&View::Unbound { project: p });
        assert!(out.contains("rapp") && out.contains("rapp ctx here rapp"), "{out}");
        let out = text(&View::BadTable { dir: "/d".into(), bad: crate::ctx_table::Bad { line: 6, why: "不认识的键".into() } });
        assert!(out.contains("/d") && out.contains("CONTEXT.md") && out.contains("6") && out.contains("不认识的键"), "{out}");
    }

    #[test]
    fn json_shape() {
        let (t, all, local, center) = world();
        let j = json(&view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap());
        assert_eq!(j["project"], json!({"id":"aaaa1111","name":"hemory"}));
        assert_eq!(j["repo"], "git@h:a/v.git");
        assert_eq!(j["entries"][1], json!({"use":"工单","kind":"mcp","where":"https://mcp.plain.com/mcp","read-only":true,"note":""}));
        assert_eq!(j["entries"][2]["path"], t.path().join("hemory-vault/notes").display().to_string());
        assert_eq!(j["entries"][2]["exists"], true);
        assert_eq!(j["entries"][3]["exists"], false);
        assert_eq!(j["notes"], "约定一\n");
        let n = json(&View::NotHere { project: all[1].clone(), repo: "git@h:a/rapp.git".into() });
        assert_eq!((n["error"].as_str(), n["repo"].as_str()), (Some("not_here"), Some("git@h:a/rapp.git")));
        assert_eq!(n["project"], json!({"id":"bbbb2222","name":"rapp"}));
        assert_eq!(n["message"], text(&View::NotHere { project: all[1].clone(), repo: "git@h:a/rapp.git".into() }));
    }

    #[test]
    fn json_of_a_dir_entry_without_a_where_and_of_the_failures() {
        let e = Entry { use_: "a".into(), kind: Kind::Dir, where_: String::new(), read_only: false, note: String::new() };
        let v = View::Table { project: None, repo: String::new(), dir: "/d".into(), table: Table { entries: vec![e], notes: String::new() } };
        let j = json(&v);
        assert!(j["entries"][0]["path"].is_null());
        assert_eq!(j["entries"][0]["exists"], false);
        assert!(text(&v).contains("（还没填）") && !text(&v).contains("不在"));
        let j = json(&View::NoTable { project: None, dir: "/d".into() });
        assert_eq!((j["error"].as_str(), j["dir"].as_str()), (Some("no_table"), Some("/d")));
        assert!(j["project"].is_null());
        let j = json(&View::BadTable { dir: "/d".into(), bad: crate::ctx_table::Bad { line: 6, why: "x".into() } });
        assert_eq!((j["error"].as_str(), j["line"].as_u64(), j["dir"].as_str()), (Some("bad_table"), Some(6), Some("/d")));
        let j = json(&View::Unbound { project: Project { id: "i".into(), name: "n".into() } });
        assert_eq!((j["error"].as_str(), j["project"]["name"].as_str()), (Some("unbound"), Some("n")));
    }

    #[test]
    fn all_lists_bound_projects_and_counts_the_deleted_ones() {
        let (_t, all, mut local, center) = world();
        local.insert("zzzz9999".into(), Here { dir: "/x".into(), repo: "r".into() });
        let a = all_output(&all, &local, &center);
        assert_eq!(a.views.len(), 2);
        assert_eq!(a.gone, 1);
        assert_eq!(all_exit(&a), 0);
        let out = all_text(&a);
        assert!(out.starts_with("hemory\n") && out.contains("\n\nrapp\n"), "{out}");
        assert!(!out.contains("zzzz9999"));
        assert!(out.ends_with("\n\n有 1 条记录的项目已经不在了\n"), "{out}");
        let j = all_json(&a);
        assert_eq!((j["ok"].clone(), j["gone"].clone()), (json!(true), json!(1)));
        assert_eq!((j["projects"][0]["ok"].clone(), j["projects"][1]["ok"].clone()), (json!(true), json!(false)));
        assert_eq!(j["projects"][1]["error"], "not_here");
    }

    #[test]
    fn all_exit_codes() {
        let (_t, all, local, center) = world();
        let only_here = all_output(&all, &BTreeMap::new(), &center);
        assert_eq!(all_exit(&only_here), 8);
        let j = all_json(&only_here);
        assert_eq!((j["ok"].clone(), j["error"].clone()), (json!(false), json!("not_here")));
        let nothing = all_output(&all, &local, &BTreeMap::new());
        assert_eq!(all_exit(&nothing), 0);
        let none = all_output(&all, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(all_exit(&none), 1);
        assert!(all_text(&none).contains("还没有项目记过上下文仓库"), "{}", all_text(&none));
        assert_eq!(all_json(&none)["projects"], json!([]));
        let mut broken = BTreeMap::new();
        broken.insert("cccc3333".to_string(), Here { dir: "/nowhere".into(), repo: "r".into() });
        let one = all_output(&all, &broken, &BTreeMap::new());
        assert_eq!(all_exit(&one), 8);
    }

    #[test]
    fn the_ls_pick_lines() {
        let all = two();
        assert!(ls_pick_message(None, &all, &Pick::None).contains("这里不在 git 仓库里"));
        assert!(ls_pick_message(None, &all, &Pick::None).contains("--all"));
        let m = ls_pick_message(None, &all, &Pick::Many(vec!["a (11111111)".into(), "b (22222222)".into()]));
        assert!(m.contains("a (11111111)") && m.contains("b (22222222)"), "{m}");
        assert!(ls_pick_message(Some("nope"), &all, &Pick::None).contains("现有的项目"));
    }

    #[test]
    fn the_unsynced_line_keeps_the_cause() {
        let none = unsynced_line(None);
        assert!(none.contains("没有在用中心服务") && !none.contains('\n'), "{none}");
        let old = unsynced_line(Some("这个中心服务太旧，没有设置同步"));
        assert!(old.contains("升级") && !old.contains('\n'), "{old}");
        let off = unsynced_line(Some("连不上中心服务（http://h:1）：connection refused"));
        assert!(off.contains("连不上") && off.contains("connection refused") && !off.contains("升级"), "{off}");
        assert!(!unsynced_line(Some("a\nb\x1b")).contains(['\n', '\x1b']));
    }
}
