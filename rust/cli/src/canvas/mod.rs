//! `rapp canvas` (canvas spec §11): the editing tool for a project canvas. Arguments, finding the
//! repo and the project a canvas file belongs to, and `new`, `add` and `set`, which change the source
//! file by editing its text only where the change is (plan A23). `check` and `rules` are in
//! `check`, `show` and `export` in `show`.

pub mod check;
pub mod show;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use rapp_canvas::edit::{add_node, replace_node, EditErr};
use rapp_canvas::fs::{inside, load, read_text, LoadErr, FILE_MAX};
use rapp_canvas::template::{resolve, BUILTIN, MERMAID};
use rapp_canvas::Canvas;
use rapp_ctx::local::Here;
use rapp_ctx::table::{add_canvas_row, class_of};
use serde_json::{json, Map, Value};

use crate::ctx::absolute;
use crate::ctx_store::{load_local, repo_root};
use crate::out::Out;
use crate::say::plain;

pub const EMPTY: &str = "{\n  \"rapp\": { \"v\": 1, \"kind\": \"source\" },\n  \"nodes\": [],\n  \"edges\": []\n}\n";

/// A new container's size (A22).
const FRAME_W: i64 = 960;
const FRAME_H: i64 = 320;
/// The gap between the lowest node and a new container.
const GAP: i64 = 40;
/// The most characters `rules` may have (§7.2).
const RULES_MAX: usize = 300;

#[derive(Debug, PartialEq)]
pub enum What {
    New { file: String },
    /// `diagram` is `--file`: a text diagram in the repo instead of a template.
    Add { file: String, template: Option<String>, label: String, class: Vec<String>, kind: Vec<String>, diagram: Option<String> },
    /// An empty string takes the key away.
    Set { file: String, frame: String, rules: Option<String>, skill: Option<String>, template: Option<String> },
    Check { file: String },
    Rules { file: String },
    Show { file: String, at: Option<u64>, out: Option<String> },
    Export { file: String, frame: String, fmt: String },
}

const VERBS: &str = "要写 new、add、set、check、rules、show 或 export";

/// The options each command takes; `--json` goes with all of them.
fn takes(sub: &str) -> &'static [&'static str] {
    match sub {
        "add" => &["--template", "--label", "--class", "--kind", "--file"],
        "set" => &["--rules", "--skill", "--template"],
        "show" => &["--at", "-o"],
        "export" => &["--as"],
        _ => &[],
    }
}

const VALUED: &[&str] = &["--template", "--label", "--class", "--kind", "--file", "--rules", "--skill", "--at", "-o", "--as"];

struct Opts {
    vals: Vec<(&'static str, String)>,
    words: Vec<String>,
    json: bool,
}

impl Opts {
    fn get(&self, k: &str) -> Option<String> {
        self.vals.iter().rev().find(|(o, _)| *o == k).map(|(_, v)| v.clone())
    }

    fn all(&self, k: &str) -> Vec<String> {
        self.vals.iter().filter(|(o, _)| *o == k).map(|(_, v)| v.clone()).collect()
    }
}

fn opts(sub: &str, args: &[String]) -> Result<Opts, String> {
    let mut o = Opts { vals: vec![], words: vec![], json: false };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !a.starts_with('-') {
            o.words.push(a.clone());
            continue;
        }
        if a == "--json" {
            o.json = true;
            continue;
        }
        let Some(&k) = VALUED.iter().find(|k| **k == a.as_str()) else { return Err(format!("不认识的选项：{a}")) };
        if !takes(sub).contains(&k) {
            return Err(format!("canvas {sub} 不用 {k}"));
        }
        // One that looks like another option is a missing value.
        match it.next() {
            Some(v) if !v.starts_with("--") => o.vals.push((k, v.clone())),
            _ => return Err(format!("{k} 后面要写值")),
        }
    }
    Ok(o)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `canvas new|add|set|check|rules|show|export …`; the bool is `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (sub, rest) = args.split_first().ok_or(VERBS)?;
    let sub = sub.as_str();
    if !matches!(sub, "new" | "add" | "set" | "check" | "rules" | "show" | "export") {
        return Err(format!("不认识的命令：canvas {sub}"));
    }
    let o = opts(sub, rest)?;
    let want = if matches!(sub, "set" | "export") { 2 } else { 1 };
    if let Some(w) = o.words.get(want) {
        return Err(format!("多写了：{w}"));
    }
    let file = o.words.first().ok_or("要写画布文件")?.clone();
    let frame = || o.words.get(1).cloned().ok_or("要写容器");
    let what = match sub {
        "new" if !file.ends_with(".canvas") => return Err(format!("画布文件要以 .canvas 结尾：{file}")),
        "new" => What::New { file },
        "add" => {
            let label = o.get("--label").ok_or("要写 --label")?;
            let (template, diagram) = (o.get("--template"), o.get("--file"));
            match (&template, &diagram) {
                (None, None) => return Err("要写 --template 或 --file".into()),
                (Some(_), Some(_)) => return Err("--template 和 --file 只能写一个".into()),
                _ => {}
            }
            let class = o.all("--class");
            if class.iter().any(|c| class_of(c).is_none()) {
                return Err("--class 只能是 code、issues、tickets、wiki、notes、canvas、other".into());
            }
            What::Add { file, template, label, class, kind: o.all("--kind"), diagram }
        }
        "set" => {
            let frame = frame()?;
            let (rules, skill, template) = (o.get("--rules"), o.get("--skill"), o.get("--template"));
            if rules.is_none() && skill.is_none() && template.is_none() {
                return Err("要写 --rules、--skill 或 --template".into());
            }
            What::Set { file, frame, rules, skill, template }
        }
        "check" => What::Check { file },
        "rules" => What::Rules { file },
        "show" => {
            let at = o.get("--at").map(|v| crate::gather::parse_when(&v, now())).transpose()?;
            What::Show { file, at, out: o.get("-o") }
        }
        _ => What::Export { file, frame: frame()?, fmt: o.get("--as").ok_or("要写 --as")? },
    };
    Ok((what, o.json))
}

/// Where a canvas file is: its repo, its path in the repo, its directory, and the project the
/// repo is recorded for on this device.
#[derive(Debug, PartialEq)]
pub struct Place {
    pub repo: PathBuf,
    /// Relative to the repo root, with `/`.
    pub rel: String,
    /// The directory of `rel` with a `/` at the end; `""` at the repo root.
    pub canvas_dir: String,
    /// The project's id.
    pub project: Option<String>,
}

/// The repo is the first directory with `.git` from the file's own directory upwards (which
/// need not exist yet). The project is the one whose recorded directory is the repo root, both
/// tidied by `ctx::absolute`; with several, the smallest id.
pub fn locate(cwd: &Path, file: &str, local: &BTreeMap<String, Here>) -> Result<Place, String> {
    let path = absolute(cwd, Some(file));
    let repo = path.parent().and_then(repo_root).ok_or_else(|| format!("{} 不在 git 仓库里", plain(file)))?;
    let parts: Vec<String> = path
        .strip_prefix(&repo)
        .map_err(|_| format!("{} 不在 git 仓库里", plain(file)))?
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let rel = parts.join("/");
    let canvas_dir = match parts.split_last() {
        Some((_, dirs)) if !dirs.is_empty() => format!("{}/", dirs.join("/")),
        _ => String::new(),
    };
    let root = absolute(&repo, None);
    let project = local.iter().find(|(_, h)| absolute(cwd, Some(&h.dir)) == root).map(|(id, _)| id.clone());
    Ok(Place { repo, rel, canvas_dir, project })
}

/// A new container (A22): 960×320, 40 below every node, at the leftmost node's `x` (0, 0 on an
/// empty canvas), named by the smallest unused `c<n>`. With `diagram` its source is that file and
/// its template the reserved `mermaid` (A5); otherwise the records of `class` and `kind`.
pub fn new_frame(source: &Canvas, template: &str, label: &str, class: &[String], kind: &[String], diagram: Option<&str>) -> Value {
    let ids: BTreeSet<&str> = source.nodes.iter().map(|n| n.id.as_str()).collect();
    let id = (1..).map(|n| format!("c{n}")).find(|c| !ids.contains(c.as_str())).expect("some number is free");
    let x = source.nodes.iter().map(|n| n.x).min().unwrap_or(0);
    let y = source.nodes.iter().map(|n| n.y.saturating_add(n.height)).max().map_or(0, |b| b.saturating_add(GAP));
    let (template, src) = match diagram {
        Some(f) => (MERMAID, json!({"file": f})),
        None => {
            let mut g = Map::new();
            if !class.is_empty() {
                g.insert("class".into(), json!(class));
            }
            if !kind.is_empty() {
                g.insert("kind".into(), json!(kind));
            }
            (template, json!({"gather": g}))
        }
    };
    json!({"id": id, "type": "group", "x": x, "y": y, "width": FRAME_W, "height": FRAME_H, "label": label,
           "rapp": {"v": 1, "role": "frame", "template": template, "source": src}})
}

/// The container `node` with its `rules`, `skill` and `template` changed: an empty string takes
/// `rules` or `skill` away. Every other key stays.
pub fn set_frame(node: &Value, rules: Option<&str>, skill: Option<&str>, template: Option<&str>) -> Result<Value, String> {
    let id = node.get("id").and_then(Value::as_str).unwrap_or("");
    let mut out = node.clone();
    let ext = match out.get_mut("rapp").and_then(Value::as_object_mut) {
        Some(e) if e.get("role").and_then(Value::as_str) == Some("frame") => e,
        _ => return Err(format!("{} 不是容器", plain(id))),
    };
    if rules.is_some_and(|r| r.chars().count() > RULES_MAX) {
        return Err(format!("要求最多 {RULES_MAX} 个字"));
    }
    if template == Some("") {
        return Err("模板不能是空的".into());
    }
    // A text diagram's container has the reserved name in place of a template (A5).
    if template.is_some() && ext.get("source").and_then(|s| s.get("file")).is_some() {
        return Err(format!("{} 画的是文本图，不用模板", plain(id)));
    }
    for (key, v) in [("rules", rules), ("skill", skill), ("template", template)] {
        match v {
            None => {}
            Some("") => {
                ext.remove(key);
            }
            Some(v) => {
                ext.insert(key.into(), json!(v));
            }
        }
    }
    Ok(out)
}

/// The source as a canvas; a fault is told by its line and column only (serde's words are English).
fn parse_source(file: &str, text: &str) -> Result<Canvas, String> {
    serde_json::from_str(text).map_err(|e| format!("{} 第 {} 行第 {} 列读不懂", plain(file), e.line(), e.column()))
}

fn edit_err(e: EditErr, id: &str) -> String {
    match e {
        // Only the part before serde's words.
        EditErr::BadJson(s) => format!("没有改：画布文件{}", s.split_once('：').map_or(s.as_str(), |(head, _)| head)),
        EditErr::NotFound => format!("没有容器 {}", plain(id)),
        EditErr::NotFrame => format!("{} 不是容器", plain(id)),
        EditErr::NotInteger(k) => format!("容器的 {k} 不是整数"),
        EditErr::BadSize => "宽和高不能小于 0".into(),
    }
}

fn load_why(e: &LoadErr) -> String {
    match e {
        LoadErr::Outside => "不在这个仓库里".into(),
        LoadErr::NotFound => "没有这个文件".into(),
        LoadErr::TooBig => format!("超过 {} KiB", FILE_MAX / 1024),
        LoadErr::NotText => "不是文字".into(),
        LoadErr::Io(_) => "读不出来".into(),
    }
}

/// Writes `text` to a file beside `path` and renames it over, keeping the file's permissions.
fn write_back(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let perms = std::fs::metadata(path).ok().map(|m| m.permissions());
    let done = (|| {
        std::fs::write(&tmp, text)?;
        if let Some(p) = perms {
            std::fs::set_permissions(&tmp, p)?;
        }
        std::fs::rename(&tmp, path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// That the template `name` is there and reads right for a container with `params`. A path not
/// in the bundle (the canvas does not use it yet) is read from the canvas directory.
fn template_ok(place: &Place, bundle: &rapp_canvas::bundle::Bundle, name: &str, params: &Map<String, Value>) -> Result<(), String> {
    let mut templates = bundle.templates.clone();
    let mut unreadable = bundle.unreadable.clone();
    let path = name.contains('/') || name.ends_with(".yaml");
    if path && !templates.contains_key(name) && !unreadable.contains_key(name) {
        match read_text(&place.repo, &format!("{}{name}", place.canvas_dir), FILE_MAX) {
            Ok(t) => {
                templates.insert(name.into(), t);
            }
            Err(LoadErr::NotFound) => {}
            Err(e) => {
                unreadable.insert(name.into(), load_why(&e));
            }
        }
    }
    resolve(name, &templates, &unreadable, params).map(|_| ()).map_err(|e| {
        let mut line = plain(&e.to_string());
        if e.why.starts_with("没有叫") {
            let ids: Vec<&str> = BUILTIN.iter().map(|(id, _)| *id).collect();
            line.push_str(&format!("\n内置的模板：{}", ids.join("、")));
        }
        line
    })
}

/// What every command runs with.
struct Env {
    out: Out,
    cwd: PathBuf,
    local: BTreeMap<String, Here>,
}

impl Env {
    fn locate(&self, file: &str) -> Place {
        locate(&self.cwd, file, &self.local).unwrap_or_else(|e| self.out.fail("failed", &e, None))
    }
}

/// The canvas's place, its files and its parsed source; any failure ends the command.
fn open(env: &Env, file: &str) -> (Place, rapp_canvas::bundle::Bundle, Canvas) {
    let out = &env.out;
    let place = env.locate(file);
    let bundle = load(&place.repo, &place.rel).unwrap_or_else(|e| out.fail("failed", &format!("{}：{}", plain(file), load_why(&e)), None));
    let source = parse_source(file, &bundle.source.text).unwrap_or_else(|e| out.fail("failed", &e, None));
    (place, bundle, source)
}

fn save(out: &Out, place: &Place, file: &str, text: &str) {
    if write_back(&place.repo.join(&place.rel), text).is_err() {
        out.fail("failed", &format!("{} 写不进去，没有改", plain(file)), None);
    }
}

/// Registers the canvas directory in the repo's `CONTEXT.md` when it has no `class: canvas` row
/// (D32, A28): whether it did, and the line to say.
fn register(place: &Place) -> (bool, String) {
    let dir = &place.canvas_dir;
    if dir.is_empty() {
        return (false, "画布文件在仓库的最上层，画布目录没登记".into());
    }
    let ctx = place.repo.join("CONTEXT.md");
    let text = match std::fs::read_to_string(&ctx) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (false, "没有 CONTEXT.md，画布目录没登记：先 rapp ctx init".into()),
        Err(_) => return (false, "CONTEXT.md 读不出来，画布目录没登记".into()),
    };
    match add_canvas_row(&text, dir) {
        Ok(Some(next)) => match write_back(&ctx, &next) {
            Ok(()) => (true, format!("已在 CONTEXT.md 里登记画布目录 {}", plain(dir))),
            Err(_) => (false, "CONTEXT.md 写不进去，画布目录没登记".into()),
        },
        Ok(None) => match rapp_ctx::canvas_dir(&place.repo) {
            Ok(Some(there)) if &there != dir => (false, format!("入口表里登记的画布目录是 {}", plain(&there))),
            _ => (false, String::new()),
        },
        Err(bad) => (false, format!("CONTEXT.md 第 {} 行：{}。画布目录没登记", bad.line, plain(&bad.why))),
    }
}

fn new(env: &Env, file: &str) -> ! {
    let out = &env.out;
    let place = env.locate(file);
    let path = place.repo.join(&place.rel);
    let there = || out.fail("failed", &format!("已经有 {} 了", plain(file)), None);
    if path.symlink_metadata().is_ok() {
        there();
    }
    if let Some(dir) = path.parent() {
        if std::fs::create_dir_all(dir).is_err() {
            out.fail("failed", &format!("建不了 {} 所在的目录", plain(file)), None);
        }
    }
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut f| f.write_all(EMPTY.as_bytes()));
    match made {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => there(),
        Err(_) => out.fail("failed", &format!("{} 写不进去", plain(file)), None),
    }
    let (registered, said) = register(&place);
    let mut line = format!("建好了 {}", plain(file));
    if !said.is_empty() {
        line.push('\n');
        line.push_str(&said);
    }
    out.ok(json!({"file": file, "registered": registered}), &line)
}

fn add(env: &Env, file: &str, template: Option<&str>, label: &str, class: &[String], kind: &[String], diagram: Option<&str>) -> ! {
    let out = &env.out;
    let (place, bundle, source) = open(env, file);
    if let Some(name) = template {
        if let Err(e) = template_ok(&place, &bundle, name, &Map::new()) {
            out.fail("failed", &e, None);
        }
    }
    if let Some(d) = diagram {
        match inside(&place.repo, d) {
            Err(LoadErr::Outside) => out.fail("failed", &format!("{} 不在这个仓库里", plain(d)), None),
            Err(LoadErr::NotFound) => out.progress(&format!("还没有 {}，容器先加上", plain(d))),
            _ => {}
        }
    }
    let node = new_frame(&source, template.unwrap_or(MERMAID), label, class, kind, diagram);
    let id = node["id"].as_str().unwrap_or_default().to_string();
    let next = add_node(&bundle.source.text, &node).unwrap_or_else(|e| out.fail("failed", &edit_err(e, &id), None));
    save(out, &place, file, &next);
    out.ok(json!({"frame": id}), &format!("加了容器 {id}"))
}

fn set(env: &Env, file: &str, frame: &str, rules: Option<&str>, skill: Option<&str>, template: Option<&str>) -> ! {
    let out = &env.out;
    let (place, bundle, _) = open(env, file);
    let doc: Value = serde_json::from_str(&bundle.source.text).unwrap_or_default();
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let Some(node) = nodes.iter().find(|n| n.get("id").and_then(Value::as_str) == Some(frame)) else {
        out.fail("failed", &format!("没有容器 {}", plain(frame)), None)
    };
    let changed = set_frame(node, rules, skill, template).unwrap_or_else(|e| out.fail("failed", &e, None));
    if let Some(name) = template {
        let params = node.pointer("/rapp/params").and_then(Value::as_object).cloned().unwrap_or_default();
        if let Err(e) = template_ok(&place, &bundle, name, &params) {
            out.fail("failed", &e, None);
        }
    }
    let next = replace_node(&bundle.source.text, frame, &changed).unwrap_or_else(|e| out.fail("failed", &edit_err(e, frame), None));
    save(out, &place, file, &next);
    out.ok(json!({"frame": frame}), "改好了")
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
    let env = Env { out, cwd, local: load_local(&rapp_net::config::home()) };
    match what {
        What::New { file } => new(&env, &file),
        What::Add { file, template, label, class, kind, diagram } => {
            add(&env, &file, template.as_deref(), &label, &class, &kind, diagram.as_deref())
        }
        What::Set { file, frame, rules, skill, template } => {
            set(&env, &file, &frame, rules.as_deref(), skill.as_deref(), template.as_deref())
        }
        What::Check { file } => check::check(&env, &file),
        What::Rules { file } => check::rules(&env, &file),
        What::Show { file, at, out } => show::show(&env, &file, at, out.as_deref()).await,
        What::Export { file, frame, fmt } => show::export_frame(&env, &file, &frame, &fmt).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PROGRESS: &str = include_str!("../../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");

    fn a(v: &[&str]) -> Result<(What, bool), String> {
        parse(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn p(line: &str) -> Result<(What, bool), String> {
        parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_the_seven() {
        let f = || "canvas/a.canvas".to_string();
        assert_eq!(p("new canvas/a.canvas"), Ok((What::New { file: f() }, false)));
        assert_eq!(
            p("add canvas/a.canvas --template board --label 工作项 --class issues --kind item --kind defect --json"),
            Ok((
                What::Add { file: f(), template: Some("board".into()), label: "工作项".into(), class: strs(&["issues"]), kind: strs(&["item", "defect"]), diagram: None },
                true
            ))
        );
        assert_eq!(
            p("add canvas/a.canvas --file docs/arch.mmd --label 架构"),
            Ok((What::Add { file: f(), template: None, label: "架构".into(), class: vec![], kind: vec![], diagram: Some("docs/arch.mmd".into()) }, false))
        );
        assert_eq!(
            a(&["set", "canvas/a.canvas", "c2", "--rules", ""]),
            Ok((What::Set { file: f(), frame: "c2".into(), rules: Some(String::new()), skill: None, template: None }, false))
        );
        assert_eq!(
            p("set canvas/a.canvas c2 --skill gather-issues --template lanes --json"),
            Ok((What::Set { file: f(), frame: "c2".into(), rules: None, skill: Some("gather-issues".into()), template: Some("lanes".into()) }, true))
        );
        assert_eq!(p("check canvas/a.canvas --json"), Ok((What::Check { file: f() }, true)));
        assert_eq!(p("rules canvas/a.canvas"), Ok((What::Rules { file: f() }, false)));
        assert_eq!(
            p("show canvas/a.canvas --at 2026-12-13T20:00:00+09:00 -o /tmp/x.canvas"),
            Ok((What::Show { file: f(), at: Some(1797159600), out: Some("/tmp/x.canvas".into()) }, false))
        );
        assert_eq!(p("show canvas/a.canvas"), Ok((What::Show { file: f(), at: None, out: None }, false)));
        assert_eq!(p("export canvas/a.canvas c2 --as csv"), Ok((What::Export { file: f(), frame: "c2".into(), fmt: "csv".into() }, false)));
    }

    #[test]
    fn refuses_bad_usage() {
        let err = |line: &str| p(line).unwrap_err();
        assert_eq!(err("add canvas/a.canvas --template board"), "要写 --label");
        assert_eq!(err("add canvas/a.canvas --label x"), "要写 --template 或 --file");
        assert_eq!(err("add canvas/a.canvas --template board --file a.mmd --label x"), "--template 和 --file 只能写一个");
        assert_eq!(err("add canvas/a.canvas --template board --label x --class board"), "--class 只能是 code、issues、tickets、wiki、notes、canvas、other");
        assert_eq!(err("set canvas/a.canvas c2"), "要写 --rules、--skill 或 --template");
        assert_eq!(err("set canvas/a.canvas"), "要写容器");
        assert_eq!(err("export canvas/a.canvas c2"), "要写 --as");
        assert_eq!(err("new canvas/a.json"), "画布文件要以 .canvas 结尾：canvas/a.json");
        assert_eq!(err("new"), "要写画布文件");
        assert_eq!(err("new a.canvas b.canvas"), "多写了：b.canvas");
        assert_eq!(err("check a.canvas --label x"), "canvas check 不用 --label");
        assert_eq!(err("show a.canvas --at"), "--at 后面要写值");
        assert!(err("show a.canvas --at yesterday").starts_with("时间要写"));
        assert_eq!(err("add a.canvas --frob"), "不认识的选项：--frob");
        assert_eq!(err("draw a.canvas"), "不认识的命令：canvas draw");
        assert_eq!(p("").unwrap_err(), "要写 new、add、set、check、rules、show 或 export");
    }

    #[test]
    fn locate_finds_repo_and_project() {
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("canvas")).unwrap();
        let mut local = BTreeMap::new();
        local.insert("p1".to_string(), Here { dir: format!("{}/./", repo.display()), repo: "git@h:a/b.git".into() });
        local.insert("p0".to_string(), Here { dir: t.path().join("other").display().to_string(), repo: "git@h:c.git".into() });

        let got = locate(&repo.join("sub"), "../canvas/a.canvas", &local).unwrap();
        assert_eq!(got.repo, repo);
        assert_eq!(got.rel, "canvas/a.canvas");
        assert_eq!(got.canvas_dir, "canvas/");
        assert_eq!(got.project.as_deref(), Some("p1"));

        // Two projects on the same repo: the smaller id.
        local.insert("p2".to_string(), Here { dir: repo.display().to_string(), repo: "git@h:a/b.git".into() });
        local.insert("a9".to_string(), Here { dir: repo.display().to_string(), repo: "git@h:a/b.git".into() });
        assert_eq!(locate(&repo, "canvas/a.canvas", &local).unwrap().project.as_deref(), Some("a9"));

        let none = locate(&repo, "canvas/deep/b.canvas", &BTreeMap::new()).unwrap();
        assert_eq!((none.rel.as_str(), none.canvas_dir.as_str(), none.project), ("canvas/deep/b.canvas", "canvas/deep/", None));
        let top = locate(&repo, "a.canvas", &BTreeMap::new()).unwrap();
        assert_eq!((top.rel.as_str(), top.canvas_dir.as_str()), ("a.canvas", ""));

        let e = locate(t.path(), "x.canvas", &local).unwrap_err();
        assert_eq!(e, "x.canvas 不在 git 仓库里");
    }

    #[test]
    fn new_frame_goes_below() {
        let c = Canvas::parse(PROGRESS).unwrap();
        let n = new_frame(&c, "board", "工作项", &strs(&["issues"]), &strs(&["item"]), None);
        assert_eq!(
            n,
            json!({"id": "c3", "type": "group", "x": 0, "y": 700, "width": 960, "height": 320, "label": "工作项",
                   "rapp": {"v": 1, "role": "frame", "template": "board", "source": {"gather": {"class": ["issues"], "kind": ["item"]}}}})
        );
        let n = new_frame(&c, "board", "架构", &[], &[], Some("docs/arch.mmd"));
        assert_eq!(n["rapp"]["template"], "mermaid");
        assert_eq!(n["rapp"]["source"], json!({"file": "docs/arch.mmd"}));
        let n = new_frame(&c, "lanes", "x", &[], &[], None);
        assert_eq!(n["rapp"]["source"], json!({"gather": {}}));

        let empty = Canvas::parse(EMPTY).unwrap();
        let n = new_frame(&empty, "lanes", "交付", &[], &[], None);
        assert_eq!((n["id"].clone(), n["x"].clone(), n["y"].clone()), (json!("c1"), json!(0), json!(0)));
        assert_eq!((n["width"].clone(), n["height"].clone()), (json!(960), json!(320)));

        // The smallest id not used; x from the leftmost node; below the lowest edge.
        let c: Canvas = serde_json::from_value(json!({"nodes": [
            {"id": "c2", "type": "group", "x": -80, "y": 100, "width": 10, "height": 50},
            {"id": "t1", "type": "text", "x": 300, "y": -40, "width": 10, "height": 10}
        ]}))
        .unwrap();
        let n = new_frame(&c, "lanes", "x", &[], &[], None);
        assert_eq!((n["id"].clone(), n["x"].clone(), n["y"].clone()), (json!("c1"), json!(-80), json!(190)));
    }

    #[test]
    fn set_frame_edits_keys() {
        let node = json!({"id": "c2", "type": "group", "x": 0, "y": 0, "width": 9, "height": 9, "x-foo": [1],
            "rapp": {"v": 1, "role": "frame", "template": "board", "rules": "旧的",
                     "source": {"gather": {"kind": ["item"]}}, "params": {"limits": {"cards": 9}}}});
        let got = set_frame(&node, Some(""), Some("gather-issues"), Some("lanes")).unwrap();
        let mut want = node.clone();
        want["rapp"].as_object_mut().unwrap().remove("rules");
        want["rapp"]["skill"] = json!("gather-issues");
        want["rapp"]["template"] = json!("lanes");
        assert_eq!(got, want);

        let got = set_frame(&node, Some("新的"), Some(""), None).unwrap();
        assert_eq!(got["rapp"]["rules"], "新的");
        assert!(got["rapp"].get("skill").is_none());
        assert_eq!(got["rapp"]["template"], "board");

        assert_eq!(set_frame(&node, Some(&"字".repeat(301)), None, None).unwrap_err(), "要求最多 300 个字");
        assert!(set_frame(&node, Some(&"字".repeat(300)), None, None).is_ok());
        assert_eq!(set_frame(&node, None, None, Some("")).unwrap_err(), "模板不能是空的");
        assert_eq!(set_frame(&json!({"id": "t1", "type": "text"}), Some("x"), None, None).unwrap_err(), "t1 不是容器");
        let diagram = json!({"id": "c3", "rapp": {"v": 1, "role": "frame", "template": "mermaid", "source": {"file": "a.mmd"}}});
        assert_eq!(set_frame(&diagram, None, None, Some("board")).unwrap_err(), "c3 画的是文本图，不用模板");
        assert_eq!(set_frame(&diagram, Some("看图"), None, None).unwrap()["rapp"]["rules"], "看图");
    }

    #[test]
    fn source_errors_show_only_the_place() {
        let e = parse_source("a.canvas", "{\n  \"nodes\": [\n    oops\n  ]\n}").unwrap_err();
        assert_eq!(e, "a.canvas 第 3 行第 5 列读不懂");
        assert_eq!(edit_err(EditErr::BadJson("第 3 行读不懂：expected value at line 3 column 5".into()), "c2"), "没有改：画布文件第 3 行读不懂");
        assert_eq!(edit_err(EditErr::NotFound, "c2"), "没有容器 c2");
        assert_eq!(edit_err(EditErr::NotFrame, "t1"), "t1 不是容器");
    }

    #[test]
    fn write_back_keeps_the_mode() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("a.canvas");
        std::fs::write(&f, "old").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o640)).unwrap();
        }
        write_back(&f, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o640);
        }
        assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 1);
    }
}
