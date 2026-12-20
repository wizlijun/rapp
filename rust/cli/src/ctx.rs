//! `rapp ctx init|here|ls`: where a project's context lives. The entries are in CONTEXT.md in a git repo;
//! rapp only records which repo and which local directory.

use crate::center::Why;
use crate::ctx_pm::{look_all, pms_from, put_under_name, Pm};
use crate::ctx_store::{common_dir, linked_worktree, load_local, origin, pick, projects_from, repo_root, save_local, Here, Origin, Pick, Project};
use crate::ctx_table::{class_word, has_password, kind_word, mask, parse as parse_table, template, Bad, Entry, Kind, Table};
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
    Speak { on: bool },
    /// `pm <项目> [设备号] [--clear]`: the project manager. Neither a device nor `clear`: show it.
    Pm { project: String, device: Option<String>, clear: bool },
    /// `pm free [设备号] [--clear]`: the free area's gardener (畅想家). Neither a device nor `clear`: show it.
    Gardener { device: Option<String>, clear: bool },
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
    let (sub, rest) = args.split_first().ok_or("要写 init、here、ls、pm 或 speak")?;
    let mut json = false;
    let mut words: Vec<&String> = vec![];
    let (mut with, mut repo, mut replace, mut all, mut clear) = (None, None, false, false, false);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match (sub.as_str(), a.as_str()) {
            (_, "--json") => json = true,
            ("init", "--with") => with = Some(names(value(&mut it, "--with")?)?),
            ("here", "--repo") => repo = Some(value(&mut it, "--repo")?.clone()),
            ("here", "--replace") => replace = true,
            ("ls", "--all") => all = true,
            ("pm", "--clear") => clear = true,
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
        "pm" => {
            let project = words.first().ok_or("要写项目")?.to_string();
            extra(2)?;
            let device = words.get(1).map(|d| d.to_string());
            // `free` is the free area's gardener; a project named free is still reached by its id.
            let gardener = project == rapp_ctx::pm::FREE;
            match &device {
                Some(_) if clear && gardener => return Err("--clear 就是去掉畅想家，不用写设备号".into()),
                Some(_) if clear => return Err("--clear 就是去掉项目经理，不用写设备号".into()),
                Some(d) if !rapp_net::crypto::is_valid_id(d) => return Err(format!("{}：{}", crate::ctx_pm::BAD_ID, shown(d))),
                _ => {}
            }
            if gardener {
                What::Gardener { device, clear }
            } else {
                What::Pm { project, device, clear }
            }
        }
        "speak" => {
            let on = match words.first().map(|w| w.as_str()) {
                Some("on") => true,
                Some("off") => false,
                Some(w) => return Err(format!("要写 on 或 off，不是：{}", shown(w))),
                None => return Err("要写 on 或 off".into()),
            };
            extra(1)?;
            What::Speak { on }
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
    Refused(String),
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

const SPEAK_BEGIN: &str = "<!-- rapp speak: begin -->";
const SPEAK_END: &str = "<!-- rapp speak: end -->";
const SPEAK_SECTION: &str = "<!-- rapp speak: begin -->
## 写给人看的话

发给人的消息（rapp emit、rapp res add 的摘要、做完时的最后一句）照这几条写：

- 像一个人对另一个人说话，先说结论，一两句。
- 不贴路径、命令和代码；要提文件，只写文件名。
- 名字、数字照抄，不估算。
- 不客套，不用 Markdown 标题和列表。

这一节由 rapp ctx speak on 写入，rapp ctx speak off 去掉。
<!-- rapp speak: end -->";

/// Byte range of the marked section, end marker included.
fn speak_span(text: &str) -> Option<(usize, usize)> {
    let b = text.find(SPEAK_BEGIN)?;
    let e = text[b..].find(SPEAK_END)? + b + SPEAK_END.len();
    Some((b, e))
}

/// The markers must be one begin followed by one end, or none at all.
fn speak_paired(text: &str) -> bool {
    let (nb, ne) = (text.matches(SPEAK_BEGIN).count(), text.matches(SPEAK_END).count());
    match (nb, ne) {
        (0, 0) => true,
        (1, 1) => text.find(SPEAK_BEGIN) < text.find(SPEAK_END),
        _ => false,
    }
}

/// The text after `speak on`: the old section replaced in place, or a new one appended.
fn speak_put(text: &str) -> String {
    if let Some((b, e)) = speak_span(text) {
        return format!("{}{}{}", &text[..b], SPEAK_SECTION, &text[e..]);
    }
    if text.is_empty() {
        SPEAK_SECTION.to_string()
    } else if text.ends_with('\n') {
        format!("{text}\n{SPEAK_SECTION}\n")
    } else {
        format!("{text}\n\n{SPEAK_SECTION}")
    }
}

/// The text after `speak off`, undoing exactly what `speak_put` added around the section.
fn speak_cut(text: &str) -> Option<String> {
    let (b, e) = speak_span(text)?;
    let (mut head, mut tail) = (&text[..b], &text[e..]);
    if let Some(t) = tail.strip_prefix('\n') {
        tail = t;
        // the blank line `speak_put` added, not a line break of the user's
        if let Some(h) = head.strip_suffix("\n\n") {
            head = &text[..h.len() + 1];
        }
    } else if tail.is_empty() {
        head = head.strip_suffix("\n\n").unwrap_or(head);
    }
    Some(format!("{head}{tail}"))
}

/// Write through a temp file next to the target, then rename over it.
fn write_whole(path: &Path, data: &str) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.rapp-tmp"));
    let res = (|| {
        std::fs::write(&tmp, data)?;
        if let Ok(m) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(&tmp, m.permissions());
        }
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// All of `speak on|off`: Ok is the files changed. Only the repo root's AGENTS.md and CLAUDE.md are touched,
/// and nothing is written unless both files can be handled.
pub fn speak_at(cwd: &Path, on: bool) -> Result<Vec<PathBuf>, InitErr> {
    let root = repo_root(cwd).ok_or(InitErr::NotARepo)?;
    let files: Vec<PathBuf> = ["AGENTS.md", "CLAUDE.md"].iter().map(|n| root.join(n)).collect();
    let io = |e: std::io::Error| InitErr::Io(e.to_string());
    let metas: Vec<Option<std::fs::Metadata>> = files.iter().map(|p| std::fs::symlink_metadata(p).ok()).collect();
    let none = metas.iter().all(|m| m.is_none());
    // (file, new text, delete instead of write)
    let mut plan: Vec<(PathBuf, String, bool)> = vec![];
    for (f, m) in files.into_iter().zip(metas) {
        let Some(m) = m else {
            if on && none {
                plan.push((f, format!("{SPEAK_SECTION}\n"), false));
            }
            continue;
        };
        if m.file_type().is_symlink() {
            // One of the two pointing at the other, inside the repo: the target is handled once, as itself.
            let other = if f.file_name().is_some_and(|n| n == "AGENTS.md") { root.join("CLAUDE.md") } else { root.join("AGENTS.md") };
            let other_plain = std::fs::symlink_metadata(&other).is_ok_and(|o| o.is_file());
            if other_plain && matches!((std::fs::canonicalize(&f), std::fs::canonicalize(&other)), (Ok(a), Ok(b)) if a == b) {
                continue;
            }
            // Off with no section in it: nothing to change, whatever it is.
            if !on && std::fs::read_to_string(&f).is_ok_and(|t| speak_span(&t).is_none()) {
                continue;
            }
            return Err(InitErr::Refused(format!("{} 是符号链接，不改它", f.display())));
        }
        let old = String::from_utf8(std::fs::read(&f).map_err(io)?).map_err(|_| InitErr::Io(format!("不是文本：{}", f.display())))?;
        if !speak_paired(&old) {
            return Err(InitErr::Refused(format!("{} 里 rapp speak 的标记不成对，先手动修好", f.display())));
        }
        let new = if on { Some(speak_put(&old)) } else { speak_cut(&old) };
        if let Some(n) = new.filter(|n| *n != old) {
            let gone = !on && n.is_empty() && old == format!("{SPEAK_SECTION}\n");
            plan.push((f, n, gone));
        }
    }
    let mut changed = vec![];
    for (f, n, gone) in plan {
        if gone { std::fs::remove_file(&f) } else { write_whole(&f, &n) }.map_err(io)?;
        changed.push(f);
    }
    Ok(changed)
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
        InitErr::Refused(m) => ("failed", m.clone()),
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

/// Project id to the ids of the devices that have its repo (`devices`, canvas spec D28). Only
/// string elements count; a missing or malformed list is no entry. Only the tests read it so far.
#[cfg_attr(not(test), allow(dead_code))]
pub fn context_devices(data: &Value) -> BTreeMap<String, Vec<String>> {
    let Some(projects) = data.get("projects").and_then(Value::as_object) else { return BTreeMap::new() };
    projects
        .iter()
        .filter_map(|(id, e)| {
            let list: Vec<String> = e.get("devices")?.as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect();
            (!list.is_empty()).then(|| (id.clone(), list))
        })
        .collect()
}

/// The center service's projects, None when it has none in a shape this version knows. Its document is
/// `projects`, `workspace` before (dropped from 2027-01-08, projects spec §5): the later one counts.
async fn center_projects(url: &str) -> Result<Option<Vec<Project>>, Why> {
    let now = crate::center::get_doc(url, "projects").await?;
    let before = crate::center::get_doc(url, "workspace").await.unwrap_or_default();
    let (first, second) = if before.0 > now.0 { (before, now) } else { (now, before) };
    Ok(projects_from(&first.1).or_else(|| projects_from(&second.1)))
}

/// This device's own copy: `shared/projects.json`, or the `shared/workspace.json` of versions before.
fn own_projects(root: &Path) -> Vec<Project> {
    let read = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(rapp_net::config::shared(root).join(name)).ok()?).ok();
    let now = read("projects.json").and_then(|v| projects_from(&v["doc"]));
    now.or_else(|| projects_from(&read("workspace.json")?)).unwrap_or_default()
}

/// The project table: the center service's when it has one, otherwise this device's copy. With it, why the
/// center service could not be asked (None: it answered).
pub(crate) async fn known_projects(root: &Path, center: &Result<String, Why>) -> (Vec<Project>, Option<Why>) {
    let asked = match center {
        Ok(url) => center_projects(url).await,
        Err(why) => Err(why.clone()),
    };
    match asked {
        Ok(Some(all)) => (all, None),
        Ok(None) => (own_projects(root), None),
        Err(why) => (own_projects(root), Some(why)),
    }
}

/// The `context` document's addresses. `before` is why asking for the projects failed: a center
/// service that could not be reached is not waited for again.
pub(crate) async fn known_repos(center: &Result<String, Why>, before: Option<&Why>) -> Result<BTreeMap<String, String>, Why> {
    known_context(center, before).await.map(|data| context_from(&data))
}

/// The `context` document's data, as [`known_repos`] asks for it.
pub(crate) async fn known_context(center: &Result<String, Why>, before: Option<&Why>) -> Result<Value, Why> {
    if let Some(why @ Why::Offline(_)) = before {
        return Err(why.clone());
    }
    let url = center.as_ref().map_err(Clone::clone)?;
    crate::center::get_doc(url, "context").await.map(|(_, data)| data)
}

/// The error code when something is not found here and the center service could not be asked.
const UNREACHABLE: &str = "center_unreachable";

/// The lines for that: why it could not be asked, `what` this device therefore does not know, and to try again.
fn unasked(why: &Why, what: &str) -> String {
    let said = crate::say::plain(&why.to_string());
    let (head, then) = match why {
        Why::Offline(_) => (said, "连上以后再试一次。"),
        Why::TooOld => (format!("问不到中心服务：{said}"), "升级中心服务以后再试一次。"),
        _ => (format!("问不到中心服务：{said}"), "连上以后再试一次。"),
    };
    format!("{head}。\n所以这台设备不知道{what}。\n{then}")
}

/// A project's name and the start of its id, one project a line.
fn project_lines(all: &[Project]) -> String {
    all.iter().map(|p| format!("  {}", crate::say::plain(&label(p)))).collect::<Vec<_>>().join("\n")
}

/// The lines for a project word that did not name exactly one project. An address with a
/// password in the word is not echoed.
pub fn not_picked(all: &[Project], word: &str, why: &Pick) -> String {
    let word = crate::say::plain(&shown(word));
    match why {
        Pick::Many(names) => {
            let list: Vec<String> = names.iter().map(|n| format!("  {}", crate::say::plain(n))).collect();
            format!("{word} 对上了不止一个项目，写全一点：\n{}", list.join("\n"))
        }
        Pick::None if all.is_empty() => format!("没有叫 {word} 的项目。还没有项目。"),
        Pick::None => format!("没有叫 {word} 的项目。现有的项目：\n{}", project_lines(all)),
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
        HereErr::PasswordInRepo => "仓库地址里带着口令或令牌，没有记。用 --repo <地址> 给一个不带的".to_string(),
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

/// `doc` with this project's `repo` set (when given) and `device` added to its `devices` (when
/// given, once; a non-list there starts over as an empty one); every other project and unknown
/// field stays. A null or non-object document starts as `{"v":1,"projects":{}}`. Without
/// `replace`, a clean address already there that differs from `repo` is refused: Err holds it.
pub fn change_context(doc: Value, id: &str, repo: Option<&str>, device: Option<&str>, replace: bool) -> Result<Value, String> {
    let mut doc = if doc.is_object() { doc } else { json!({"v": 1, "projects": {}}) };
    if let Some(repo) = repo {
        let existing = context_from(&doc).remove(id);
        if let Some(e) = existing.filter(|e| e != repo && !replace) {
            return Err(e);
        }
    }
    if !doc.get("projects").is_some_and(Value::is_object) {
        doc["projects"] = json!({});
    }
    let slot = &mut doc["projects"][id];
    if !slot.is_object() {
        *slot = json!({});
    }
    if let Some(repo) = repo {
        slot["repo"] = json!(repo);
    }
    if let Some(device) = device {
        if !slot["devices"].is_array() {
            slot["devices"] = json!([]);
        }
        let list = slot["devices"].as_array_mut().expect("just made a list");
        if !list.iter().any(|d| d.as_str() == Some(device)) {
            list.push(json!(device));
        }
    }
    Ok(doc)
}

#[derive(Debug, PartialEq)]
pub enum CenterErr {
    /// Another device wrote this address in between.
    Differs(String),
    /// Why it was not written.
    Unreachable(Why),
}

/// Writes this project's repo and/or this device's id into the center service's `context` document.
pub(crate) async fn write_center(url: &str, id: &str, repo: Option<&str>, device: Option<&str>, replace: bool, now: u64) -> Result<(), CenterErr> {
    let refused = std::cell::RefCell::new(None);
    let change = |doc: Value| match change_context(doc.clone(), id, repo, device, replace) {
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

/// The project a view is of, when it is of one.
pub fn view_project(v: &View) -> Option<&Project> {
    match v {
        View::Table { project, .. } | View::NoTable { project, .. } => project.as_ref(),
        View::NotHere { project, .. } | View::Unbound { project } => Some(project),
        View::BadTable { .. } => None,
    }
}

fn label(p: &Project) -> String {
    format!("{} ({})", p.name, p.id.chars().take(8).collect::<String>())
}

/// What to type after `rapp ctx here`, safe to paste into a shell: the name when it is a plain word and
/// no other project in `all` has it, otherwise the id. An empty `all` means the others are not known.
fn ask_word(p: &Project, all: &[Project]) -> String {
    let word = !p.name.is_empty() && !p.name.starts_with('-') && p.name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let shared = all.iter().filter(|o| o.name == p.name).count() > 1;
    crate::say::plain(if word && !shared { &p.name } else { &p.id })
}

/// Both paths exist and are the same place once symlinks are resolved.
fn same_dir(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// The directory all worktrees of the repo at `repo` share, symlinks resolved.
fn common(repo: &Path) -> Option<PathBuf> {
    common_dir(repo)?.canonicalize().ok()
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
        let at = |same: &dyn Fn(&Path) -> bool| -> Vec<&Project> {
            all.iter().filter(|p| local.get(&p.id).is_some_and(|h| same(Path::new(&h.dir)))).collect()
        };
        let mut bound = at(&|dir| same_dir(&root, dir));
        if bound.is_empty() {
            // Another worktree of a recorded repo is that project too.
            if let Some(mine) = common(&root) {
                bound = at(&|dir| common(dir).as_ref() == Some(&mine));
            }
        }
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

/// The error code and the line for a view that is not a table. `all` is for `ask_word`.
fn failure(v: &View, all: &[Project]) -> Option<(&'static str, String)> {
    let plain = crate::say::plain;
    Some(match v {
        View::Table { .. } => return None,
        View::NotHere { project, repo } => (
            "not_here",
            format!(
                "{}\n上下文仓库  {}\n这台设备上还没有。\n拉下来以后，在仓库里运行：\n  rapp ctx here {}",
                plain(&project.name),
                plain(repo),
                ask_word(project, all)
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
            format!("{} 还没有上下文仓库\n在它的仓库里运行：rapp ctx here {}", plain(&project.name), ask_word(project, all)),
        ),
    })
}

/// The error code, the line and the JSON fields `ls` ends with for a view that is not a table. `why` is
/// why the center service could not be asked for the repos: then "no context repo" is not known to be true.
pub fn ls_failure(v: &View, all: &[Project], why: Option<&Why>) -> Option<(&'static str, String, Value)> {
    if let (View::Unbound { project }, Some(why)) = (v, why) {
        let line = unasked(why, &format!(" {} 的上下文仓库在哪", crate::say::plain(&project.name)));
        return Some((UNREACHABLE, line, json!({"project": {"id": project.id, "name": project.name}})));
    }
    failure(v, all).map(|(code, line)| (code, line, json_in(v, Seen { all, keys: None })))
}

/// What a view is shown with beside itself.
#[derive(Clone, Copy, Default)]
pub struct Seen<'a> {
    /// The other projects, for `ask_word`.
    all: &'a [Project],
    /// The hosts the key vault has a key for, when this device has a pass to one that says (auth spec §8).
    keys: Option<&'a str>,
}

impl Seen<'_> {
    /// Whether the vault has the key for this entry; None for one that needs none, and when it is not known.
    fn vault_key(&self, e: &Entry) -> Option<bool> {
        self.keys.filter(|_| e.kind == Kind::Mcp && !e.where_.is_empty()).map(|k| rapp_net::auth_pack::has_key(k, &e.where_))
    }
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

/// The body's lines without its title: a first line with one `#`, and the blank lines after it.
fn conventions(notes: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = notes.trim_end().lines().collect();
    let title = |l: &str| l.strip_prefix('#').is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace));
    if lines.first().is_some_and(|l| title(l)) {
        let blank = lines[1..].iter().take_while(|l| l.trim().is_empty()).count();
        lines.drain(..1 + blank);
    }
    lines
}

fn table_text(project: &Option<Project>, repo: &str, dir: &Path, table: &Table, seen: Seen) -> String {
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
            if let Some(has) = seen.vault_key(e) {
                extra.push(if has { "金库有钥匙" } else { "金库没有钥匙" }.to_string());
            }
            let kind = match e.class {
                Some(c) => format!("{} · {}", kind_word(e.kind), class_word(c)),
                None => kind_word(e.kind).to_string(),
            };
            let mut row = vec![plain(&e.use_), kind, place];
            if !extra.is_empty() {
                row.push(extra.join("  "));
            }
            grid.push(row);
        }
        out.push_str(&crate::say::columns(&grid));
    }
    let notes = conventions(&table.notes);
    if !notes.is_empty() {
        out.push_str("\n约定\n");
        for l in notes.iter().take(40) {
            // Masked last: dropping a control character can complete an address.
            out.push_str(mask(&plain(&l.replace('\t', "  "))).trim_end());
            out.push('\n');
        }
        if notes.len() > 40 {
            out.push_str(&format!("还有 {} 行，见 CONTEXT.md\n", notes.len() - 40));
        }
    }
    out
}

#[cfg(test)]
fn text(v: &View) -> String {
    text_in(v, Seen::default())
}

/// The text for a view. A failure's text has no final newline and is what `json_in` calls `message`.
fn text_in(v: &View, seen: Seen) -> String {
    match v {
        View::Table { project, repo, dir, table } => table_text(project, repo, dir, table, seen),
        other => failure(other, seen.all).map(|f| f.1).unwrap_or_default(),
    }
}

fn project_json(p: &Option<Project>) -> Value {
    p.as_ref().map_or(Value::Null, |p| json!({"id": p.id, "name": p.name}))
}

#[cfg(test)]
fn json(v: &View) -> Value {
    json_in(v, Seen::default())
}

/// The view as JSON: the raw strings, not the terminal-safe text; only passwords in the notes are
/// masked. Failures have `error` and `message`.
fn json_in(v: &View, seen: Seen) -> Value {
    let message = failure(v, seen.all).map(|f| f.1).unwrap_or_default();
    match v {
        View::Table { project, repo, dir, table } => {
            let entries: Vec<Value> = rows(dir, table)
                .iter()
                .map(|r| {
                    let e = r.entry;
                    let mut o = json!({"use": e.use_, "kind": kind_word(e.kind), "where": e.where_, "read-only": e.read_only, "note": e.note});
                    if let Some(c) = e.class {
                        o["class"] = json!(class_word(c));
                    }
                    if e.kind == Kind::Dir {
                        o["path"] = r.path.as_ref().map_or(Value::Null, |p| json!(p.display().to_string()));
                        o["exists"] = json!(r.exists);
                    }
                    if let Some(has) = seen.vault_key(e) {
                        o["vault-key"] = json!(has);
                    }
                    o
                })
                .collect();
            json!({"project": project_json(project), "repo": repo, "dir": dir.display().to_string(), "entries": entries, "notes": mask(&table.notes)})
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
    known: Vec<Project>,
    /// Why the center service could not be asked; None: it answered.
    why: Option<Why>,
    /// See [`Seen`].
    keys: Option<String>,
    /// The project managers, by project id: only the projects that have one.
    pub pms: BTreeMap<String, Pm>,
    /// The free area's gardener (畅想家), when there is one.
    pub gardener: Option<Pm>,
}

impl All {
    fn seen(&self) -> Seen<'_> {
        Seen { all: &self.known, keys: self.keys.as_deref() }
    }

    /// With why the projects and the repos could not be asked for. Without the project table nothing
    /// is known to be deleted.
    pub fn asked(mut self, projects: Option<Why>, repos: Option<Why>) -> All {
        if projects.is_some() {
            self.gone = 0;
        }
        self.why = projects.or(repos);
        self
    }

    /// `text` with the project manager's line under the project's name, when it has one.
    fn with_pm(&self, v: &View, text: &str) -> String {
        match view_project(v).and_then(|p| self.pms.get(&p.id)) {
            Some(pm) => put_under_name(text, &pm.line()),
            None => text.to_string(),
        }
    }

    /// The lines for an empty list that may only be empty because nobody could be asked.
    fn unsure(&self) -> Option<String> {
        self.why.as_ref().filter(|_| self.views.is_empty()).map(|w| unasked(w, "哪些项目有上下文仓库"))
    }
}

pub fn all_output(all: &[Project], local: &BTreeMap<String, Here>, center: &BTreeMap<String, String>) -> All {
    let ids: BTreeSet<&String> = center.keys().chain(local.keys()).collect();
    let views = all.iter().filter(|p| ids.contains(&p.id)).map(|p| project_view(p, local, center)).collect();
    let gone = ids.iter().filter(|id| !all.iter().any(|p| &p.id == **id)).count();
    All { views, gone, known: all.to_vec(), why: None, keys: None, pms: BTreeMap::new(), gardener: None }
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
    let mut parts: Vec<String> = a.views.iter().map(|v| a.with_pm(v, text_in(v, a.seen()).trim_end())).collect();
    if parts.is_empty() {
        parts.push(a.unsure().unwrap_or_else(|| "还没有项目记过上下文仓库。\n在项目的仓库里运行：rapp ctx here <项目>".into()));
    }
    if let Some(g) = &a.gardener {
        parts.insert(0, g.gardener_line());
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
            let mut o = json_in(v, a.seen());
            o["ok"] = json!(matches!(v, View::Table { .. }));
            if let Some(pm) = view_project(v).and_then(|p| a.pms.get(&p.id)) {
                o["pm"] = pm.json();
            }
            o
        })
        .collect();
    let code = all_exit(a);
    let mut o = json!({"ok": code == 0, "projects": projects, "gone": a.gone, "gardener": a.gardener.as_ref().map(Pm::json)});
    if code != 0 {
        let (error, message) = match (code, a.views.is_empty(), a.unsure()) {
            (_, _, Some(line)) => (UNREACHABLE, line),
            (8, ..) => ("not_here", "这台设备上还没有这些项目的上下文仓库".to_string()),
            (_, true, _) => ("failed", "还没有项目记过上下文仓库".into()),
            _ => ("failed", "没有哪个项目的入口表能读出来".into()),
        };
        o["error"] = json!(error);
        o["message"] = json!(message);
    }
    o
}

/// `ls` without `--all` (design §4, §16 S1): the gardener's line first, as `ls --all` has it, and `gardener` in the JSON
/// (null when there is none; the text is then as it was).
pub fn put_gardener(j: &mut Value, text: &str, g: Option<&Pm>) -> String {
    j["gardener"] = g.map_or(Value::Null, Pm::json);
    match g {
        Some(g) => format!("{}\n\n{text}", g.gardener_line()),
        None => text.to_string(),
    }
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

/// The error code and the lines when the word (or, for `ls`, the current directory) named no single
/// project. `unasked_why` is why the center service could not be asked for the projects: then a word that is
/// not found here may still be a project.
pub fn pick_failure(word: Option<&str>, all: &[Project], why: &Pick, unasked_why: Option<&Why>) -> (&'static str, String) {
    let (Some(w), Pick::None, Some(reason)) = (word, why, unasked_why) else {
        return ("failed", ls_pick_message(word, all, why));
    };
    let mut line = unasked(reason, &format!("有没有叫 {} 的项目", crate::say::plain(&shown(w))));
    if !all.is_empty() {
        line.push_str(&format!("\n这台设备知道的项目：\n{}", project_lines(all)));
    }
    (UNREACHABLE, line)
}

/// The one extra line `here` prints when the center service was not updated.
pub fn unsynced_line(why: &Why) -> String {
    let w = crate::say::plain(&why.to_string());
    let then = match why {
        Why::NoCenter => "用上之后，再运行同一条命令就好。",
        Why::TooOld => "先升级中心服务，再运行同一条命令。",
        _ => "好了之后再运行同一条命令就好。",
    };
    format!("{w}，别的设备暂时看不到。{then}")
}

/// What `here` prints when it is done. `unsynced` is why the center service was not updated.
pub fn here_text(p: &Project, all: &[Project], plan: &HerePlan, worktree: bool, unsynced: Option<&Why>) -> String {
    let plain = crate::say::plain;
    let mut out = format!("{}\n上下文仓库  {}\n本机目录    {}", plain(&p.name), plain(&plan.repo), plain(&plan.dir.display().to_string()));
    if worktree {
        out.push_str(&format!("\n这个目录是 git worktree。删掉它以后，要在主仓库里再运行一次 rapp ctx here {}", ask_word(p, all)));
    }
    if let Some(why) = unsynced {
        out.push('\n');
        out.push_str(&unsynced_line(why));
    }
    out
}

async fn ls(out: Out, project: Option<String>, all: bool) -> ! {
    let root = rapp_net::config::home();
    let center = crate::center::url().await;
    let (known, no_projects) = known_projects(&root, &center).await;
    let (theirs, pms, gardener, no_repos) = match known_context(&center, no_projects.as_ref()).await {
        Ok(data) => (context_from(&data), pms_from(&data), rapp_ctx::pm::gardener_from(&data), None),
        Err(why) => (BTreeMap::new(), BTreeMap::new(), None, Some(why)),
    };
    let url = center.as_ref().ok().map(String::as_str);
    let local = load_local(&root);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let keys = rapp_net::auth_pack::keys_here(&crate::ipc::local_dir(), now);
    if all {
        let mut a = All { keys, ..all_output(&known, &local, &theirs).asked(no_projects, no_repos) };
        // A project that has only a project manager is listed too.
        for p in known.iter().filter(|p| pms.contains_key(&p.id)) {
            if !a.views.iter().any(|v| view_project(v).is_some_and(|q| q.id == p.id)) {
                a.views.push(View::Unbound { project: p.clone() });
            }
        }
        let looked = look_all(pms.values().chain(gardener.as_ref()).cloned().collect(), url).await;
        a.pms = pms.iter().filter_map(|(id, d)| Some((id.clone(), looked.get(d)?.clone()))).collect();
        a.gardener = gardener.map(|d| looked.get(&d).cloned().unwrap_or(Pm { device: d, ..Default::default() }));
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
        Err(why) => {
            let (code, line) = pick_failure(project.as_deref(), &known, &why, no_projects.as_ref());
            out.fail(code, &line, None)
        }
        Ok(v) => {
            let pm_device = view_project(&v).and_then(|p| pms.get(&p.id));
            let mut looked = match (pm_device, &gardener) {
                (None, None) => BTreeMap::new(),
                _ => look_all(pm_device.into_iter().chain(gardener.as_ref()).cloned().collect(), url).await,
            };
            let gardener = gardener.map(|d| looked.get(&d).cloned().unwrap_or(Pm { device: d, ..Default::default() }));
            let pm = pm_device.and_then(|d| looked.remove(d));
            match ls_failure(&v, &known, no_repos.as_ref()) {
                None => {
                    let seen = Seen { all: &known, keys: keys.as_deref() };
                    let (mut j, mut t) = (json_in(&v, seen), text_in(&v, seen).trim_end().to_string());
                    if let Some(pm) = &pm {
                        j["pm"] = pm.json();
                        t = put_under_name(&t, &pm.line());
                    }
                    let t = put_gardener(&mut j, &t, gardener.as_ref());
                    out.ok(j, &t)
                }
                Some((code, mut line, mut extra)) => {
                    if let Some(pm) = &pm {
                        extra["pm"] = pm.json();
                        line = put_under_name(&line, &pm.line());
                    }
                    // The JSON has it as `gardener`; its `message` stays the failure's.
                    let shown = put_gardener(&mut extra, &line, gardener.as_ref());
                    out.fail_with(code, if out.json { &line } else { &shown }, extra)
                }
            }
        }
    }
}

async fn here(out: Out, project: String, dir: Option<String>, repo: Option<String>, replace: bool) -> ! {
    let repo = match repo.as_deref().map(str::trim) {
        Some("") => out.fail("usage", "--repo 后面要写地址", None),
        other => other.map(str::to_string),
    };
    let refuse = |e: HereErr| -> ! {
        let (code, line) = here_message(&e);
        out.fail(code, &line, None)
    };
    // Before `absolute`, which turns "://" into ":/": an address given here by mistake is not echoed.
    if dir.as_deref().is_some_and(has_password) {
        refuse(HereErr::PasswordInRepo)
    }
    let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
    let dir = absolute(&cwd, dir.as_deref());
    if !dir.is_dir() {
        out.fail("failed", &format!("没有这个目录：{}", crate::say::plain(&dir.display().to_string())), None);
    }
    let root = rapp_net::config::home();
    let center = crate::center::url().await;
    let (all, no_projects) = known_projects(&root, &center).await;
    let picked = match pick(&all, &project) {
        Ok(p) => p.clone(),
        Err(why) => {
            let (code, line) = pick_failure(Some(&project), &all, &why, no_projects.as_ref());
            out.fail(code, &line, None)
        }
    };
    let (center_repo, mut unsynced) = match known_repos(&center, no_projects.as_ref()).await {
        Ok(mut repos) => (repos.remove(&picked.id), None),
        Err(why) => (None, Some(why)),
    };
    let plan = here_plan(&dir, repo.as_deref(), replace, center_repo.as_deref()).unwrap_or_else(|e| refuse(e));
    // This device's id goes in every time (A27); the address only when it should change.
    let device = crate::ctx_store::own_device_id(&crate::ipc::local_dir());
    if let (true, None, Ok(url)) = (plan.write_center || device.is_some(), &unsynced, &center) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let repo = plan.write_center.then_some(plan.repo.as_str());
        match write_center(url, &picked.id, repo, device.as_deref(), replace, now).await {
            Ok(()) => {}
            Err(CenterErr::Differs(theirs)) => refuse(HereErr::Differs { center: theirs, here: plan.repo.clone() }),
            Err(CenterErr::Unreachable(why)) => unsynced = Some(why),
        }
    }
    let dir_text = plan.dir.display().to_string();
    let mut table = load_local(&root);
    table.insert(picked.id.clone(), Here { dir: dir_text.clone(), repo: plan.repo.clone() });
    if let Err(e) = save_local(&root, &table) {
        out.fail("failed", &format!("没写成：{}", crate::say::plain(&e.to_string())), None);
    }
    let worktree = linked_worktree(&plan.dir);
    out.ok(
        json!({"project": {"id": picked.id, "name": picked.name}, "repo": plan.repo, "dir": dir_text, "worktree": worktree, "center": unsynced.is_none()}),
        &here_text(&picked, &all, &plan, worktree, unsynced.as_ref()),
    )
}

pub async fn run(what: What, json: bool) {
    // Not from a card marked 外部风险 (external-risk card spec §5): it does not go through the service, which is asked first.
    crate::ipc::risk_check().await;
    let out = Out { json };
    match what {
        What::Init { with } => {
            let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
            match init_at(&cwd, &with) {
                Ok(f) => out.ok(
                    json!({"file": f.display().to_string()}),
                    &format!(
                        "已写好 {}\n下一步：rapp ctx here <项目>\n想让这个项目里的 Agent 写给人的话说人话，可以运行 rapp ctx speak on（可以不做）",
                        f.display()
                    ),
                ),
                Err(e) => {
                    let (code, line) = init_message(&e);
                    out.fail(code, &line, None)
                }
            }
        }
        What::Speak { on } => {
            let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
            match speak_at(&cwd, on) {
                Ok(files) => {
                    let list: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
                    let mut text: Vec<String> = list.iter().map(|f| format!("改了：{f}")).collect();
                    if text.is_empty() {
                        text.push("没有要改的".into());
                    } else if on {
                        text.push("这个项目里的 Agent 写给人的话会照这一节写；不想要就运行 rapp ctx speak off".into());
                    }
                    out.ok(json!({"changed": list}), &text.join("\n"))
                }
                Err(e) => {
                    let (code, line) = init_message(&e);
                    out.fail(code, &line, None)
                }
            }
        }
        What::Here { project, dir, repo, replace } => here(out, project, dir, repo, replace).await,
        What::Ls { project, all } => ls(out, project, all).await,
        What::Pm { project, device, clear } => pm(out, project, device, clear).await,
        What::Gardener { device, clear } => gardener(out, device, clear).await,
    }
}

/// `rapp ctx pm free`: shows, sets or clears the free area's gardener (畅想家, `free.gardener` in the center service's
/// `context` document), with the same checks as `pm`.
async fn gardener(out: Out, device: Option<String>, clear: bool) -> ! {
    use crate::ctx_pm::{center_devices, unreachable_for, Refusal};
    let what = match (&device, clear) {
        (Some(_), _) => "没有设畅想家",
        (None, true) => "没有去掉畅想家",
        (None, false) => "看不到畅想家",
    };
    let refuse = |r: Refusal| -> ! { out.fail_with(r.code, &r.line, json!({})) };
    let away = |why: Why| -> ! { refuse(unreachable_for(&why, what, "畅想家")) };
    let url = crate::center::url().await.unwrap_or_else(|why| away(why));
    let (_, data) = crate::center::get_doc(&url, "context").await.unwrap_or_else(|why| away(why));
    let before = rapp_ctx::pm::gardener_from(&data);
    let looked = |d: String| async { look_all(BTreeSet::from([d.clone()]), Some(&url)).await.remove(&d).unwrap_or(Pm { device: d, ..Default::default() }) };
    let Some(device) = device else {
        if !clear {
            let Some(d) = before else {
                out.fail_with("no_gardener", "还没有畅想家。\n设一个：rapp ctx pm free <设备号>（设备号用 rapp hosts 看）", json!({}))
            };
            let g = looked(d).await;
            out.ok(json!({"gardener": g.json()}), &g.gardener_line())
        }
        let Some(old) = before else { out.ok(json!({"gardener": null, "before": null}), "本来就没有畅想家") };
        write_gardener(&url, None).await.unwrap_or_else(|why| away(why));
        out.ok(json!({"gardener": null, "before": old}), &format!("不再有畅想家（原来是 {old}）"))
    };
    let own = crate::ctx_store::own_device_id(&crate::ipc::local_dir());
    let known = if own.as_deref() == Some(device.as_str()) {
        BTreeMap::new()
    } else {
        center_devices(&url).await.unwrap_or_else(|why| away(why))
    };
    if !rapp_ctx::pm::of_the_key(&device, own.as_deref(), known.keys().map(String::as_str)) {
        let line = format!("设备号 {device} 不是这把钥匙下的设备，没有设。\n畅想家只能是同一把钥匙下的设备；rapp hosts 列出它们的设备号。");
        refuse(Refusal { code: "not_same_key", line, project: None })
    }
    if before.as_deref() != Some(device.as_str()) {
        write_gardener(&url, Some(&device)).await.unwrap_or_else(|why| away(why));
    }
    let g = looked(device).await;
    let mut line = format!("畅想家：{}", g.words());
    if let Some(old) = before.as_deref().filter(|o| *o != g.device) {
        line.push_str(&format!("\n原来是 {old}"));
    }
    out.ok(json!({"gardener": g.json(), "before": before}), &line)
}

/// Sets (or, for None, removes) the free area's gardener in the center service's `context` document.
async fn write_gardener(url: &str, device: Option<&str>) -> Result<(), Why> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    crate::center::edit_doc(url, "context", now, &|doc| rapp_ctx::pm::change_gardener(doc, device)).await
}

/// `rapp ctx pm`: shows, sets or clears the project manager in the center service's `context` document. Only a device
/// that uses the center service of the key can (as `here` writes there), and only a device of that key can be one.
async fn pm(out: Out, project: String, device: Option<String>, clear: bool) -> ! {
    use crate::ctx_pm::{center_devices, may_be_pm, none_yet, pm_of, project_at, unreachable, Refusal};
    let what = match (&device, clear) {
        (Some(_), _) => "没有设项目经理",
        (None, true) => "没有去掉项目经理",
        (None, false) => "看不到项目经理",
    };
    let refuse = |r: Refusal| -> ! {
        let extra = r.project.as_ref().map_or(json!({}), |p| json!({"project": {"id": p.id, "name": p.name}}));
        out.fail_with(r.code, &r.line, extra)
    };
    let (url, p) = project_at(&project, what).await.unwrap_or_else(|r| refuse(r));
    let before = pm_of(&url, &p, what).await.unwrap_or_else(|r| refuse(r));
    let name = crate::say::plain(&p.name);
    let pj = json!({"id": p.id, "name": p.name});
    let looked = |d: String| async { look_all(BTreeSet::from([d.clone()]), Some(&url)).await.remove(&d).unwrap_or(Pm { device: d, ..Default::default() }) };
    let Some(device) = device else {
        if !clear {
            let Some(d) = before else { refuse(none_yet(&p)) };
            let pm = looked(d).await;
            out.ok(json!({"project": pj, "pm": pm.json()}), &format!("{name}\n{}", pm.line()))
        }
        let Some(old) = before else { out.ok(json!({"project": pj, "pm": null, "before": null}), &format!("{name} 本来就没有项目经理")) };
        write_pm(&url, &p.id, None).await.unwrap_or_else(|why| refuse(unreachable(&why, what)));
        out.ok(json!({"project": pj, "pm": null, "before": old}), &format!("{name} 不再有项目经理（原来是 {old}）"))
    };
    let own = crate::ctx_store::own_device_id(&crate::ipc::local_dir());
    let known = if own.as_deref() == Some(device.as_str()) {
        BTreeMap::new()
    } else {
        center_devices(&url).await.unwrap_or_else(|why| refuse(unreachable(&why, what)))
    };
    if let Err(line) = may_be_pm(&device, own.as_deref(), &known) {
        refuse(Refusal { code: "not_same_key", line, project: Some(p.clone()) })
    }
    if before.as_deref() != Some(device.as_str()) {
        write_pm(&url, &p.id, Some(&device)).await.unwrap_or_else(|why| refuse(unreachable(&why, what)));
    }
    let pm = looked(device).await;
    let mut line = format!("{name} 的项目经理：{}", pm.words());
    if let Some(old) = before.as_deref().filter(|o| *o != pm.device) {
        line.push_str(&format!("\n原来是 {old}"));
    }
    out.ok(json!({"project": pj, "pm": pm.json(), "before": before}), &line)
}

/// Sets (or, for None, removes) the project manager of the project `id` in the center service's `context` document.
async fn write_pm(url: &str, id: &str, device: Option<&str>) -> Result<(), Why> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    crate::center::edit_doc(url, "context", now, &|doc| crate::ctx_pm::change_pm(doc, id, device)).await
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

    fn repo() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join(".git")).unwrap();
        t
    }

    #[test]
    fn pm_parses() {
        let pm = |project: &str, device: Option<&str>, clear: bool| What::Pm { project: project.into(), device: device.map(String::from), clear };
        assert_eq!(parse(&s(&["pm", "hemory"])), Ok((pm("hemory", None, false), false)));
        assert_eq!(parse(&s(&["pm", "hemory", "537063009", "--json"])), Ok((pm("hemory", Some("537063009"), false), true)));
        assert_eq!(parse(&s(&["pm", "--clear", "hemory"])), Ok((pm("hemory", None, true), false)));
        for (bad, why) in [
            (&["pm"][..], "要写项目"),
            (&["pm", "hemory", "12345"], "9 位数字"),
            (&["pm", "hemory", "012345678"], "9 位数字"),
            (&["pm", "hemory", "537063009", "--clear"], "--clear"),
            (&["pm", "hemory", "537063009", "x"], "多写了"),
            (&["pm", "hemory", "--all"], "不认识的选项"),
        ] {
            let e = parse(&s(bad)).unwrap_err();
            assert!(e.contains(why), "{bad:?}: {e}");
        }
        let e = parse(&s(&["pm", "hemory", "https://u:secret@h/x"])).unwrap_err();
        assert!(!e.contains("secret"), "{e}");
    }

    #[test]
    fn speak_parses() {
        assert_eq!(parse(&s(&["speak", "on"])), Ok((What::Speak { on: true }, false)));
        assert_eq!(parse(&s(&["speak", "off", "--json"])), Ok((What::Speak { on: false }, true)));
        assert!(parse(&s(&["speak"])).is_err());
        assert!(parse(&s(&["speak", "x"])).is_err());
        assert!(parse(&s(&["speak", "on", "off"])).is_err());
    }

    #[test]
    fn speak_on_appends_once() {
        let t = repo();
        let a = t.path().join("AGENTS.md");
        fs::write(&a, "# 规则\n- 一\n").unwrap();
        assert_eq!(speak_at(t.path(), true), Ok(vec![a.clone()]));
        assert_eq!(speak_at(t.path(), true), Ok(vec![]));
        let got = fs::read_to_string(&a).unwrap();
        assert!(got.starts_with("# 规则\n- 一\n"));
        assert!(got.contains(SPEAK_SECTION));
        assert_eq!(got.matches(SPEAK_BEGIN).count(), 1);
        assert!(!t.path().join("CLAUDE.md").exists());
    }

    #[test]
    fn speak_on_creates_both_when_none() {
        let t = repo();
        let got = speak_at(t.path(), true).unwrap();
        assert_eq!(got, vec![t.path().join("AGENTS.md"), t.path().join("CLAUDE.md")]);
        for f in got {
            assert_eq!(fs::read_to_string(f).unwrap().trim_end(), SPEAK_SECTION);
        }
    }

    #[test]
    fn speak_on_replaces_old_section() {
        let t = repo();
        let a = t.path().join("CLAUDE.md");
        fs::write(&a, format!("前\n{SPEAK_BEGIN}\n旧的字\n{SPEAK_END}\n后\n")).unwrap();
        assert_eq!(speak_at(t.path(), true), Ok(vec![a.clone()]));
        assert_eq!(fs::read_to_string(&a).unwrap(), format!("前\n{SPEAK_SECTION}\n后\n"));
    }

    #[test]
    fn speak_off_removes_and_deletes_empty() {
        let t = repo();
        let a = t.path().join("AGENTS.md");
        let c = t.path().join("CLAUDE.md");
        fs::write(&a, "# 规则\n- 一\n").unwrap();
        fs::write(&c, "没有换行结尾").unwrap();
        speak_at(t.path(), true).unwrap();
        assert!(fs::read_to_string(&c).unwrap().contains(SPEAK_BEGIN));
        assert_eq!(speak_at(t.path(), false), Ok(vec![a.clone(), c.clone()]));
        assert_eq!(fs::read(&a).unwrap(), "# 规则\n- 一\n".as_bytes());
        assert_eq!(fs::read(&c).unwrap(), "没有换行结尾".as_bytes());

        let t = repo();
        speak_at(t.path(), true).unwrap();
        assert_eq!(speak_at(t.path(), false).unwrap().len(), 2);
        assert!(!t.path().join("AGENTS.md").exists() && !t.path().join("CLAUDE.md").exists());
    }

    #[test]
    fn speak_mid_file_section_keeps_lines_apart() {
        let t = repo();
        let a = t.path().join("CLAUDE.md");
        fs::write(&a, format!("前\n{SPEAK_BEGIN}\n旧的字\n{SPEAK_END}\n后\n")).unwrap();
        speak_at(t.path(), true).unwrap();
        assert_eq!(speak_at(t.path(), false), Ok(vec![a.clone()]));
        assert_eq!(fs::read_to_string(&a).unwrap(), "前\n后\n");
    }

    #[test]
    fn speak_keeps_a_preexisting_empty_file() {
        let t = repo();
        let a = t.path().join("AGENTS.md");
        fs::write(&a, "").unwrap();
        speak_at(t.path(), true).unwrap();
        assert!(fs::read_to_string(&a).unwrap().contains(SPEAK_BEGIN));
        assert!(!t.path().join("CLAUDE.md").exists());
        speak_at(t.path(), false).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"");
        fs::write(&a, "\n  \n").unwrap();
        speak_at(t.path(), true).unwrap();
        speak_at(t.path(), false).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"\n  \n");
    }

    #[test]
    fn speak_unpaired_markers_change_nothing() {
        for bad in [format!("x\n{SPEAK_BEGIN}\n没有结尾\n"), format!("{SPEAK_END}\n先结尾\n{SPEAK_BEGIN}\n")] {
            for on in [true, false] {
                let t = repo();
                let a = t.path().join("AGENTS.md");
                let c = t.path().join("CLAUDE.md");
                fs::write(&a, "好的\n").unwrap();
                fs::write(&c, &bad).unwrap();
                let e = speak_at(t.path(), on).unwrap_err();
                assert!(matches!(&e, InitErr::Refused(m) if m.contains("标记不成对")), "{e:?}");
                assert_eq!(fs::read_to_string(&a).unwrap(), "好的\n");
                assert_eq!(fs::read_to_string(&c).unwrap(), bad);
            }
        }
    }

    #[test]
    #[cfg(unix)]
    fn speak_refuses_a_symlink_and_changes_nothing() {
        let t = repo();
        let a = t.path().join("AGENTS.md");
        let real = t.path().join("real.md");
        fs::write(&a, "好的\n").unwrap();
        let target = speak_put("目标\n");
        fs::write(&real, &target).unwrap();
        std::os::unix::fs::symlink(&real, t.path().join("CLAUDE.md")).unwrap();
        for on in [true, false] {
            assert!(matches!(speak_at(t.path(), on), Err(InitErr::Refused(_))));
            assert_eq!(fs::read_to_string(&a).unwrap(), "好的\n");
            assert_eq!(fs::read_to_string(&real).unwrap(), target);
        }
    }

    #[test]
    #[cfg(unix)]
    fn speak_writes_the_target_of_a_link_between_the_two_once() {
        for (real_name, link_name) in [("AGENTS.md", "CLAUDE.md"), ("CLAUDE.md", "AGENTS.md")] {
            let t = repo();
            let real = t.path().join(real_name);
            fs::write(&real, "好的\n").unwrap();
            std::os::unix::fs::symlink(real_name, t.path().join(link_name)).unwrap();
            assert_eq!(speak_at(t.path(), true).unwrap(), vec![real.clone()]);
            assert!(fs::read_to_string(&real).unwrap().contains("rapp speak"));
            assert!(fs::symlink_metadata(t.path().join(link_name)).unwrap().file_type().is_symlink());
            assert_eq!(speak_at(t.path(), false).unwrap(), vec![real.clone()]);
            assert_eq!(fs::read_to_string(&real).unwrap(), "好的\n");
        }
    }

    #[test]
    #[cfg(unix)]
    fn speak_off_with_no_section_in_a_symlink_changes_nothing() {
        let t = repo();
        let real = t.path().join("real.md");
        fs::write(&real, "目标\n").unwrap();
        fs::write(t.path().join("AGENTS.md"), "好的\n").unwrap();
        std::os::unix::fs::symlink(&real, t.path().join("CLAUDE.md")).unwrap();
        assert_eq!(speak_at(t.path(), false), Ok(vec![]));
    }

    #[test]
    fn speak_off_without_section_is_noop() {
        let t = repo();
        let a = t.path().join("AGENTS.md");
        fs::write(&a, "原样\n").unwrap();
        assert_eq!(speak_at(t.path(), false), Ok(vec![]));
        assert_eq!(fs::read_to_string(&a).unwrap(), "原样\n");
    }

    #[test]
    fn speak_outside_repo() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(speak_at(t.path(), true), Err(InitErr::NotARepo));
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
        let out = change_context(doc, "mine", Some("r1"), None, false).unwrap();
        assert_eq!(out, json!({"v":1,"keep":7,"projects":{"other":{"repo":"r2","x":1},"mine":{"note":"n","repo":"r1"}}}));
    }

    #[test]
    fn change_context_starts_from_nothing() {
        let want = json!({"v":1,"projects":{"mine":{"repo":"r1"}}});
        assert_eq!(change_context(Value::Null, "mine", Some("r1"), None, false), Ok(want.clone()));
        assert_eq!(change_context(json!([1]), "mine", Some("r1"), None, false), Ok(want));
    }

    #[test]
    fn change_context_refuses_an_address_written_in_between() {
        let doc = json!({"v":1,"projects":{"mine":{"repo":"r-other"}}});
        assert_eq!(change_context(doc.clone(), "mine", Some("r1"), None, false), Err("r-other".to_string()));
        assert_eq!(change_context(doc.clone(), "mine", Some("r-other"), None, false), Ok(doc.clone()));
        assert_eq!(change_context(doc.clone(), "mine", Some("r1"), None, true).unwrap()["projects"]["mine"]["repo"], "r1");
        // A device alone never touches the address, so it is never refused.
        assert_eq!(change_context(doc, "mine", None, Some("7"), false).unwrap()["projects"]["mine"], json!({"repo":"r-other","devices":["7"]}));
        // An address with a password is not a clean one: it is overwritten.
        let bad = json!({"projects":{"mine":{"repo":"https://u:p@h/x"}}});
        assert_eq!(change_context(bad, "mine", Some("r1"), None, false).unwrap()["projects"]["mine"]["repo"], "r1");
    }

    #[test]
    fn change_context_adds_this_device_once() {
        let doc = json!({"v":1,"projects":{"p":{"repo":"git@h:a/a.git","x":1},"q":{"repo":"r"}}});
        let once = change_context(doc, "p", None, Some("250068177"), false).unwrap();
        let twice = change_context(once.clone(), "p", None, Some("250068177"), false).unwrap();
        assert_eq!(once, twice);
        assert_eq!(twice, json!({"v":1,"projects":{"p":{"repo":"git@h:a/a.git","x":1,"devices":["250068177"]},"q":{"repo":"r"}}}));
        let not_a_list = json!({"projects":{"p":{"repo":"r","devices":"bad"}}});
        assert_eq!(change_context(not_a_list, "p", None, Some("250068177"), false).unwrap()["projects"]["p"]["devices"], json!(["250068177"]));
        let other = json!({"projects":{"p":{"repo":"r","devices":["462920235", 5]}}});
        assert_eq!(change_context(other, "p", None, Some("250068177"), false).unwrap()["projects"]["p"]["devices"], json!(["462920235", 5, "250068177"]));
        // Both at once, from nothing.
        assert_eq!(change_context(Value::Null, "p", Some("r1"), Some("1"), false), Ok(json!({"v":1,"projects":{"p":{"repo":"r1","devices":["1"]}}})));
    }

    #[test]
    fn context_from_tolerates_devices() {
        let d = json!({"projects":{"a":{"repo":"git@h:a/a.git","devices":["1"]},"b":{"repo":"r","devices":"x"},"c":{"devices":["2", 3, null]}}});
        assert_eq!(context_from(&d).get("a").map(String::as_str), Some("git@h:a/a.git"));
        let devices = context_devices(&d);
        assert_eq!(devices, BTreeMap::from([("a".to_string(), vec!["1".to_string()]), ("c".to_string(), vec!["2".to_string()])]));
        assert!(context_devices(&Value::Null).is_empty());
    }

    /// The table alone, asking `center` if there is one.
    async fn projects(root: &Path, center: Option<&str>) -> Vec<Project> {
        known_projects(root, &center.map(str::to_string).ok_or(Why::NoCenter)).await.0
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

    /// What the app really writes there (gui/lib/state/workspace_sync.dart): items under keys.
    #[tokio::test]
    async fn the_centers_projects_are_items_under_keys() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("shared")).unwrap();
        fs::write(t.path().join("shared/workspace.json"), r#"{"projects":[{"id":"local0001","name":"local"}]}"#).unwrap();
        let doc = r#"{"at":3,"data":{"v":1,"items":{
            "f:1/desktop:":{"at":1,"v":{"device":"1","bundle":"desktop:","name":"桌面"}},
            "p:aaaa":{"at":1,"v":{"id":"aaaa","name":"hemory","members":[]}},
            "p:bbbb":{"at":1,"v":{"id":"bbbb","name":"rapp","members":[]}},
            "p:cccc":{"at":1,"v":{"id":"cccc","name":"new"}},
            "p:dddd":{"at":1,"v":null},
            "z:1":{"at":1,"v":{"device":"1"}}},
            "order":["p:bbbb","p:aaaa","f:1/desktop:","z:1"],"order_at":2,"gone":{"p:eeee":1},"alias":{"old":"aaaa"}}}"#;
        let (url, _) = serve(vec![ok_json(doc)]).await;
        let names: Vec<String> = projects(t.path(), Some(&url)).await.into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["rapp", "hemory", "new"]);
        // No projects there is an answer; a shape this version cannot read is not.
        let (url, _) = serve(vec![ok_json(r#"{"at":3,"data":{"v":1,"items":{},"order":[]}}"#)]).await;
        assert!(projects(t.path(), Some(&url)).await.is_empty());
        let (url, _) = serve(vec![ok_json(r#"{"at":3,"data":{"v":9}}"#)]).await;
        assert_eq!(projects(t.path(), Some(&url)).await[0].name, "local");
    }

    /// `projects` and its old name `workspace` (projects spec §4.3): the later one counts. A center service put
    /// back to the version before only changes the old one.
    #[tokio::test]
    async fn of_the_two_names_the_later_one_counts() {
        let t = tempfile::tempdir().unwrap();
        let doc = |at: u64, name: &str| ok_json(&json!({"at":at,"data":{"v":1,"items":{"p:a":{"at":1,"v":{"id":"a","name":name}}},"order":[]}}).to_string());
        let none = || ok_json(r#"{"at":0,"data":null}"#);
        for (now, before, want) in [
            (doc(5, "now"), doc(5, "before"), "now"),
            (doc(9, "now"), doc(5, "before"), "now"),
            (doc(5, "now"), doc(9, "before"), "before"),
            (none(), doc(9, "before"), "before"),
            (doc(5, "now"), none(), "now"),
            (doc(5, "now"), reply("500 Oops", "{}"), "now"),
        ] {
            let (url, seen) = serve(vec![now, before]).await;
            assert_eq!(projects(t.path(), Some(&url)).await, vec![Project { id: "a".into(), name: want.into() }]);
            let seen = seen.lock().unwrap();
            assert!(seen[0].starts_with("GET /prefs/v1/projects ") && seen[1].starts_with("GET /prefs/v1/workspace "), "{seen:?}");
        }
    }

    #[tokio::test]
    async fn this_devices_copy_is_projects_json_then_the_old_one() {
        let t = tempfile::tempdir().unwrap();
        let shared = t.path().join("shared");
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join("workspace.json"), r#"{"version":1,"projects":[{"id":"o","name":"old"}]}"#).unwrap();
        assert_eq!(projects(t.path(), None).await[0].name, "old");
        fs::write(shared.join("projects.json"), r#"{"at":3,"by":"1","doc":{"v":1,"items":{"p:n":{"at":1,"v":{"id":"n","name":"new"}}},"order":["p:n"]}}"#).unwrap();
        assert_eq!(projects(t.path(), None).await, vec![Project { id: "n".into(), name: "new".into() }]);
        fs::write(shared.join("projects.json"), "{x").unwrap();
        assert_eq!(projects(t.path(), None).await[0].name, "old");
    }

    #[test]
    fn the_documented_sample_has_its_project() {
        let first = include_str!("../../../services/center/api/samples/prefs.ndjson").lines().next().unwrap();
        let all: Value = serde_json::from_str(first).unwrap();
        assert_eq!(projects_from(&all["projects"]["data"]), Some(vec![Project { id: "pj1".into(), name: "rapp".into() }]));
    }

    #[tokio::test]
    async fn the_center_step_keeps_other_projects_after_a_conflict() {
        let (url, seen) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{}}}"#),
            conflict(r#"{"at":9,"data":{"v":1,"projects":{"other":{"repo":"r2"}}}}"#),
            no_content(),
        ])
        .await;
        assert_eq!(write_center(&url, "mine", Some("r1"), None, false, 20).await, Ok(()));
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
        assert_eq!(write_center(&url, "mine", Some("r1"), None, false, 20).await, Ok(()));
        assert_eq!(body_of(&seen.lock().unwrap()[2])["data"], json!({"v":1,"projects":{"mine":{"repo":"r1"}}}));
    }

    #[tokio::test]
    async fn the_center_step_reports_an_address_written_in_between() {
        let (url, _) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{"mine":{"repo":"r-other"}}}}"#),
            no_content(),
        ])
        .await;
        assert_eq!(write_center(&url, "mine", Some("r1"), None, false, 20).await, Err(CenterErr::Differs("r-other".into())));
        assert!(matches!(write_center("http://127.0.0.1:1", "mine", Some("r1"), None, false, 20).await, Err(CenterErr::Unreachable(why)) if why.to_string().contains("连不上")));
    }

    #[tokio::test]
    async fn the_center_step_adds_this_device_and_keeps_the_address() {
        let (url, seen) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{"mine":{"repo":"r-other","devices":["9"]}}}}"#),
            no_content(),
        ])
        .await;
        assert_eq!(write_center(&url, "mine", None, Some("1"), false, 20).await, Ok(()));
        assert_eq!(body_of(&seen.lock().unwrap()[1])["data"], json!({"v":1,"projects":{"mine":{"repo":"r-other","devices":["9","1"]}}}));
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
        let e = Entry { use_: "a".into(), kind: Kind::Dir, where_: "gone/".into(), read_only: true, note: "n".into(), class: None };
        let out = text(&View::Table { project: None, repo: String::new(), dir, table: Table { entries: vec![e], notes: String::new() } });
        assert!(out.lines().any(|l| l.ends_with("n  只读  不在")), "{out}");
        assert!(!out.contains("约定"));
    }

    fn class_view() -> View {
        let table = crate::ctx_table::parse("---\nentries:\n  - use: 画布\n    class: canvas\n    kind: dir\n    where: canvas/\n  - use: 需求\n    kind: api\n    where: https://ones.example/api\n---\n").unwrap();
        View::Table { project: None, repo: String::new(), dir: "/d".into(), table }
    }

    #[test]
    fn ls_text_shows_class() {
        let out = text(&class_view());
        assert!(out.lines().any(|l| l.starts_with("画布") && l.contains(" dir · canvas ")), "{out}");
        assert!(out.lines().any(|l| l.starts_with("需求") && l.contains(" api ") && !l.contains('·')), "{out}");
    }

    #[test]
    fn ls_json_has_class_only_when_set() {
        let j = json(&class_view());
        assert_eq!(j["entries"][0]["class"], "canvas");
        assert_eq!(j["entries"][0]["kind"], "dir");
        assert_eq!(j["entries"][1]["kind"], "api");
        assert!(j["entries"][1].get("class").is_none(), "{j}");
        assert!(j["entries"][1].get("path").is_none(), "{j}");
        // An api row never asks the key vault, even when it has a key for that host.
        let j = json_in(&class_view(), Seen { all: &[], keys: Some("ones.example") });
        assert!(j["entries"][1].get("vault-key").is_none(), "{j}");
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

    fn notes_view(notes: &str) -> View {
        View::Table { project: None, repo: "r".into(), dir: "/d".into(), table: Table { entries: vec![], notes: notes.into() } }
    }

    #[test]
    fn a_password_in_the_body_is_masked_and_the_rest_stays() {
        let v = notes_view("- 库 postgres://u:hunter2@db/x 只读\n- 仓库 https://ghp_hunter2@github.com/a/b.git\n- 干净 https://u@h/x git@h:a/b.git\n");
        let want = "- 库 postgres://***@db/x 只读\n- 仓库 https://***@github.com/a/b.git\n- 干净 https://u@h/x git@h:a/b.git\n";
        assert!(text(&v).ends_with(&format!("约定\n{want}")), "{}", text(&v));
        assert_eq!(json(&v)["notes"], want);
        // A control character is dropped when printing, so it cannot hide an address.
        assert!(!text(&notes_view("https:\u{1}//u:hunter2@h/x\n")).contains("hunter2"));
    }

    #[test]
    fn text_drops_the_title_of_the_body() {
        let v = notes_view("# hemory 的上下文\n\n- 需求先在 ONES 里建，再开分支。\n- 没定的想法写进 notes/，不进代码仓。\n");
        assert!(text(&v).ends_with("\n\n约定\n- 需求先在 ONES 里建，再开分支。\n- 没定的想法写进 notes/，不进代码仓。\n"), "{}", text(&v));
        assert!(json(&v)["notes"].as_str().unwrap().starts_with("# hemory 的上下文\n\n- 需求"));
        assert!(!text(&notes_view("# 只有标题\n\n")).contains("约定"));
        // Only a first line with one #.
        assert!(text(&notes_view("## 小节\n- 一\n")).contains("约定\n## 小节\n- 一\n"));
        assert!(text(&notes_view("#12 是什么\n")).contains("约定\n#12 是什么\n"));
        assert!(text(&notes_view("- 一\n# 二\n")).contains("约定\n- 一\n# 二\n"));
        // The limit counts what is left.
        let body: String = (1..=41).map(|i| format!("第 {i} 行\n")).collect();
        let out = text(&notes_view(&format!("# 标题\n\n{body}")));
        assert!(out.contains("第 40 行\n") && out.ends_with("还有 1 行，见 CONTEXT.md\n"), "{out}");
    }

    #[test]
    fn right_after_init_there_are_no_conventions() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join(".git")).unwrap();
        init_at(t.path(), &s(&["plain"])).unwrap();
        let out = text(&view(None, t.path(), &[], &BTreeMap::new(), &BTreeMap::new()).unwrap());
        assert!(out.contains("工单") && !out.contains("约定") && !out.contains("去掉"), "{out}");
    }

    /// `wt` as `git worktree add` makes it next to `main`.
    fn link_worktree(main: &Path, wt: &Path) {
        let meta = main.join(".git/worktrees").join(wt.file_name().unwrap());
        fs::create_dir_all(&meta).unwrap();
        fs::write(meta.join("commondir"), "../..\n").unwrap();
        fs::create_dir_all(wt.join("sub")).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
    }

    #[test]
    fn a_worktree_of_a_bound_repo_is_that_project() {
        let (t, all, mut local, center) = world();
        let main = t.path().join("hemory-vault");
        let (wt, wt2) = (t.path().join("wt"), t.path().join("wt2"));
        link_worktree(&main, &wt);
        link_worktree(&main, &wt2);
        let by_name = view(Some("hemory"), Path::new("/"), &all, &local, &center);
        assert!(matches!(&by_name, Ok(View::Table { dir, .. }) if dir == &main));
        assert_eq!(view(None, &wt.join("sub"), &all, &local, &center), by_name);
        // Another project recorded at a worktree: that directory is its own, the third one is both.
        local.insert("bbbb2222".into(), Here { dir: wt.display().to_string(), repo: "git@h:a/rapp.git".into() });
        assert_eq!(view(None, &main, &all, &local, &center), by_name);
        assert!(matches!(view(None, &wt, &all, &local, &center), Ok(View::NoTable { project: Some(p), .. }) if p.name == "rapp"));
        assert!(matches!(view(None, &wt2, &all, &local, &center), Err(Pick::Many(v)) if v.len() == 2));
    }

    #[test]
    fn the_main_checkout_of_a_recorded_worktree_is_that_project() {
        let (t, all, mut local, center) = world();
        let (main, wt) = (t.path().join("hemory-vault"), t.path().join("wt"));
        link_worktree(&main, &wt);
        fs::copy(main.join("CONTEXT.md"), wt.join("CONTEXT.md")).unwrap();
        local.get_mut("aaaa1111").unwrap().dir = wt.display().to_string();
        assert!(matches!(view(None, &main, &all, &local, &center), Ok(View::Table { project: Some(p), dir, .. }) if p.name == "hemory" && dir == wt));
    }

    #[test]
    fn a_submodule_of_a_bound_repo_is_not_that_project() {
        let (t, all, local, center) = world();
        let main = t.path().join("hemory-vault");
        fs::create_dir_all(main.join(".git/modules/sm")).unwrap();
        fs::create_dir_all(main.join("sm")).unwrap();
        fs::write(main.join("sm/.git"), "gitdir: ../.git/modules/sm\n").unwrap();
        assert!(matches!(view(None, &main.join("sm"), &all, &local, &center), Ok(View::NoTable { project: None, .. })));
    }

    #[test]
    fn the_next_step_can_be_pasted() {
        let next = |name: &str| text(&View::Unbound { project: Project { id: "bbbb2222".into(), name: name.into() } });
        for ok in ["rapp", "记忆", "a-b_c.2"] {
            assert!(next(ok).ends_with(&format!("rapp ctx here {ok}")), "{}", next(ok));
        }
        for odd in ["", "a b", "a;b", "$(x)", "a'b", "-x", "--all", "a/b", "a&b", "（旧）"] {
            assert!(next(odd).ends_with("rapp ctx here bbbb2222"), "{}", next(odd));
        }
    }

    #[test]
    fn text_never_passes_terminal_escapes() {
        let e = Entry { use_: "a\x1b[31m".into(), kind: Kind::Mcp, where_: "x\x07".into(), read_only: false, note: "n\x1b]0;t\x07".into(), class: None };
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
    fn mcp_rows_say_whether_the_vault_has_the_key() {
        let (_t, all, local, center) = world();
        let v = view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap();
        let row = |keys| text_in(&v, Seen { all: &all, keys }).lines().find(|l| l.starts_with("工单")).unwrap().to_string();
        let entry = |keys| json_in(&v, Seen { all: &all, keys })["entries"].clone();
        assert!(row(Some("mcp.plain.com")).ends_with("只读  金库有钥匙"), "{}", row(Some("mcp.plain.com")));
        assert!(row(Some("other.com")).ends_with("只读  金库没有钥匙"));
        assert!(row(None).ends_with("只读"));
        let e = entry(Some("mcp.plain.com"));
        assert_eq!(e[1]["vault-key"], true);
        assert_eq!(entry(Some("other.com"))[1]["vault-key"], false);
        // Neither a repo nor a row that has no address yet.
        assert!(e[0].get("vault-key").is_none() && e[4].get("vault-key").is_none(), "{e}");
        assert!(entry(None)[1].get("vault-key").is_none());
        let every = All { keys: Some("mcp.plain.com".into()), ..all_output(&all, &local, &center) };
        assert!(all_text(&every).contains("金库有钥匙") && all_json(&every).to_string().contains("vault-key"));
    }

    #[test]
    fn json_shape() {
        let (t, all, local, center) = world();
        let j = json(&view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap());
        assert_eq!(j["project"], json!({"id":"aaaa1111","name":"hemory"}));
        assert_eq!(j["repo"], "git@h:a/v.git");
        assert_eq!(j["entries"][1], json!({"use":"工单","kind":"mcp","where":"https://mcp.plain.com/mcp","read-only":true,"note":""}));
        assert_eq!(j["entries"][2]["path"], t.path().join("hemory-vault").join("notes").display().to_string());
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
        let e = Entry { use_: "a".into(), kind: Kind::Dir, where_: String::new(), read_only: false, note: String::new(), class: None };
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
    fn pm_free_is_the_gardener() {
        let g = |device: Option<&str>, clear| What::Gardener { device: device.map(String::from), clear };
        assert_eq!(parse(&s(&["pm", "free"])), Ok((g(None, false), false)));
        assert_eq!(parse(&s(&["pm", "free", "537063009", "--json"])), Ok((g(Some("537063009"), false), true)));
        assert_eq!(parse(&s(&["pm", "free", "--clear"])), Ok((g(None, true), false)));
        assert!(parse(&s(&["pm", "free", "12"])).unwrap_err().contains("9 位数字"));
        assert!(parse(&s(&["pm", "free", "537063009", "--clear"])).unwrap_err().contains("--clear"));
        assert!(parse(&s(&["pm", "free", "537063009", "x"])).unwrap_err().contains("多写了"));
    }

    #[test]
    fn all_text_puts_the_gardener_first() {
        let (_t, all, local, center) = world();
        let plain = all_output(&all, &local, &center);
        let before = all_text(&plain);
        assert!(all_json(&plain).as_object().unwrap().contains_key("gardener"));
        assert_eq!(all_json(&plain)["gardener"], Value::Null);
        let pm = Pm { device: "250068177".into(), device_name: Some("Mac-A".into()), host_name: Some("森·太一".into()), online: Some(true), here: false };
        let a = All { gardener: Some(pm.clone()), ..all_output(&all, &local, &center) };
        let out = all_text(&a);
        assert_eq!(out, format!("{}\n\n{before}", pm.gardener_line()), "{out}");
        assert_eq!(all_json(&a)["gardener"], pm.json());
        // Nothing else changes when there is none.
        assert!(before.starts_with("hemory\n"), "{before}");
    }

    /// Merge 12-20 (Host 3, design §4, §16 S1): `ls` without `--all` has the gardener too, the way `ls --all` does.
    #[test]
    fn ls_puts_the_gardener_first_too() {
        let (_t, all, local, center) = world();
        let v = project_view(&all[0], &local, &center);
        let t = text(&v).trim_end().to_string();
        let pm = Pm { device: "250068177".into(), device_name: Some("Mac-A".into()), host_name: Some("森·太一".into()), online: Some(true), here: false };
        let mut j = json(&v);
        assert_eq!(put_gardener(&mut j, &t, Some(&pm)), format!("{}\n\n{t}", pm.gardener_line()));
        assert_eq!(j["gardener"], pm.json());
        // None: the text as it was, `gardener` null in the JSON.
        let mut j = json(&v);
        assert_eq!(put_gardener(&mut j, &t, None), t);
        assert!(j.as_object().unwrap().contains_key("gardener"));
        assert_eq!(j["gardener"], Value::Null);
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
        let none = unsynced_line(&Why::NoCenter);
        assert!(none.contains("没有在用中心服务") && !none.contains('\n'), "{none}");
        let gone = unsynced_line(&Why::NoService);
        assert!(gone.contains("没有在运行") && !gone.contains("中心服务"), "{gone}");
        let old = unsynced_line(&Why::TooOld);
        assert!(old.contains("太旧") && old.contains("升级") && !old.contains('\n'), "{old}");
        let off = unsynced_line(&Why::Offline("连不上中心服务（http://h:1）：connection refused".into()));
        assert!(off.contains("连不上") && off.contains("connection refused") && !off.contains("升级"), "{off}");
        assert!(!unsynced_line(&Why::Reply("a\nb\x1b".into())).contains(['\n', '\x1b']));
    }

    fn reasons() -> Vec<(Why, &'static str)> {
        vec![
            (Why::NoService, "问不到中心服务：本机的 rApp 服务没有在运行。"),
            (Why::NoCenter, "问不到中心服务：没有在用中心服务。"),
            (Why::TooOld, "问不到中心服务：这个中心服务太旧，没有设置同步。"),
            (Why::Offline("连不上中心服务（http://h:1）：超时".into()), "连不上中心服务（http://h:1）：超时。"),
            (Why::Reply("中心服务回了 500".into()), "问不到中心服务：中心服务回了 500。"),
        ]
    }

    #[test]
    fn unbound_is_not_claimed_when_the_center_could_not_be_asked() {
        let (_t, all, local, center) = world();
        let v = View::Unbound { project: all[2].clone() };
        for (why, first) in reasons() {
            let (code, line, extra) = ls_failure(&v, &all, Some(&why)).unwrap();
            assert_eq!((code, line.lines().next()), ("center_unreachable", Some(first)));
            assert!(line.contains("不知道 空 的上下文仓库在哪") && line.contains("再试一次") && !line.contains("ctx here"), "{line}");
            assert_eq!(extra, json!({"project": {"id": "cccc3333", "name": "空"}}));
        }
        let (code, line, extra) = ls_failure(&v, &all, None).unwrap();
        assert_eq!((code, line, extra), ("unbound", text(&v), json(&v)));
        // What the local copy knows stays as it is.
        let gone = Why::NoService;
        assert_eq!(ls_failure(&view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap(), &all, Some(&gone)), None);
        for v in [
            View::NotHere { project: all[1].clone(), repo: "r".into() },
            View::NoTable { project: None, dir: "/d".into() },
            View::BadTable { dir: "/d".into(), bad: Bad { line: 6, why: "x".into() } },
        ] {
            assert_eq!(ls_failure(&v, &all, Some(&gone)), ls_failure(&v, &all, None));
        }
    }

    #[test]
    fn a_word_that_is_not_found_may_be_a_project_when_the_center_could_not_be_asked() {
        let all = two();
        for (why, first) in reasons() {
            let (code, line) = pick_failure(Some("nope"), &all, &Pick::None, Some(&why));
            assert_eq!((code, line.lines().next()), ("center_unreachable", Some(first)));
            assert!(line.contains("有没有叫 nope 的项目") && line.ends_with("  hemory (abcd1234)\n  other (abcd9999)"), "{line}");
            let (_, line) = pick_failure(Some("nope"), &[], &Pick::None, Some(&why));
            assert!(!line.contains("还没有项目") && line.ends_with("再试一次。"), "{line}");
        }
        let (_, line) = pick_failure(Some("https://u:secret@h/x"), &all, &Pick::None, Some(&Why::NoCenter));
        assert!(!line.contains("secret"), "{line}");
        // Found twice, no repo around, or a center that answered: as before.
        let many = Pick::Many(vec!["a (11111111)".into()]);
        for (word, pick, why) in [(Some("a"), &many, Some(&Why::NoCenter)), (None, &Pick::None, Some(&Why::NoCenter)), (Some("nope"), &Pick::None, None)] {
            assert_eq!(pick_failure(word, &all, pick, why), ("failed", ls_pick_message(word, &all, pick)));
        }
    }

    #[test]
    fn an_empty_all_is_not_claimed_when_the_center_could_not_be_asked() {
        let (_t, all, mut local, center) = world();
        let none = BTreeMap::new();
        for (why, first) in reasons() {
            for (projects, repos) in [(Some(why.clone()), None), (None, Some(why.clone()))] {
                let a = all_output(&all, &none, &BTreeMap::new()).asked(projects, repos);
                let out = all_text(&a);
                assert_eq!((all_exit(&a), out.lines().next()), (1, Some(first)));
                assert!(out.ends_with("再试一次。\n") && !out.contains("ctx here"), "{out}");
                let j = all_json(&a);
                assert_eq!((j["ok"].clone(), j["error"].clone(), j["projects"].clone()), (json!(false), json!("center_unreachable"), json!([])));
                assert_eq!(j["message"], out.trim_end());
            }
        }
        // With something to show nothing is added, and no record is called deleted without the project table.
        local.insert("zzzz9999".into(), Here { dir: "/x".into(), repo: "r".into() });
        let a = all_output(&all, &local, &center).asked(Some(Why::NoCenter), Some(Why::NoCenter));
        let out = all_text(&a);
        assert!(all_exit(&a) == 0 && !out.contains("中心服务") && !out.contains("已经不在"), "{out}");
        assert_eq!(all_text(&all_output(&all, &none, &BTreeMap::new()).asked(None, None)), all_text(&all_output(&all, &none, &BTreeMap::new())));
    }

    #[tokio::test]
    async fn the_repos_are_not_asked_for_again_only_when_there_was_no_connection() {
        let t = tempfile::tempdir().unwrap();
        // Nothing listens there.
        let down = Ok("http://127.0.0.1:1".to_string());
        let (_, why) = known_projects(t.path(), &down).await;
        assert!(matches!(&why, Some(Why::Offline(_))));
        let (url, seen) = serve(vec![reply("500 Oops", "{}"), ok_json(r#"{"at":1,"data":{"projects":{"a":{"repo":"r"}}}}"#)]).await;
        let up = Ok(url);
        assert_eq!(known_repos(&up, why.as_ref()).await, Err(why.unwrap()));
        assert!(seen.lock().unwrap().is_empty());
        let (_, why) = known_projects(t.path(), &up).await;
        assert!(matches!(&why, Some(Why::Reply(_))));
        assert_eq!(known_repos(&up, why.as_ref()).await.unwrap()["a"], "r");
        assert_eq!(known_repos(&Err(Why::NoCenter), Some(&Why::NoCenter)).await, Err(Why::NoCenter));
    }

    #[test]
    fn the_next_step_uses_the_id_when_two_projects_share_the_name() {
        let all = vec![Project { id: "bbbb2222".into(), name: "rapp".into() }, Project { id: "cccc3333".into(), name: "rapp".into() }];
        let v = View::NotHere { project: all[0].clone(), repo: "r".into() };
        let (_, line, extra) = ls_failure(&v, &all, None).unwrap();
        assert!(line.ends_with("rapp ctx here bbbb2222"), "{line}");
        assert_eq!(extra["message"], line);
        assert!(ls_failure(&v, &all[..1], None).unwrap().1.ends_with("rapp ctx here rapp"));
        let center = BTreeMap::from([("bbbb2222".to_string(), "r".to_string())]);
        let a = all_output(&all, &BTreeMap::new(), &center);
        assert!(all_text(&a).contains("rapp ctx here bbbb2222"));
        assert!(all_json(&a)["projects"][0]["message"].as_str().unwrap().contains("rapp ctx here bbbb2222"));
    }

    #[test]
    fn here_text_lines() {
        let all = two();
        let plan = HerePlan { dir: "/d".into(), repo: "r".into(), write_center: true };
        assert_eq!(here_text(&all[0], &all, &plan, false, None), "hemory\n上下文仓库  r\n本机目录    /d");
        let wt = here_text(&all[0], &all, &plan, true, Some(&Why::NoCenter));
        let lines: Vec<&str> = wt.lines().collect();
        assert_eq!(lines.len(), 5);
        assert!(lines[3].contains("git worktree") && lines[3].contains("主仓库") && lines[3].ends_with("rapp ctx here hemory"), "{wt}");
        assert_eq!(lines[4], unsynced_line(&Why::NoCenter));
    }
}
