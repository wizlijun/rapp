//! `rapp canvas check` and `rules` (canvas spec §11): what is wrong with a canvas and where its data
//! should come from, and what each container asks of whoever fills it.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

use rapp_canvas::bundle::Bundle;
use rapp_canvas::fs::{inside, load, read_text, FILE_MAX};
use rapp_canvas::schema::check_canvas;
use rapp_canvas::template::{resolve, Axis};
use rapp_canvas::{frame_of, Canvas, Frame, Source};
use rapp_ctx::table::{class_of, parse, Bad, Table};
use serde_json::{json, Value};

use super::{load_why, open, Env, Place};
use crate::say::plain;

/// One thing `check` found: an error makes the canvas wrong, the rest are warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub node: Option<String>,
    pub why: String,
    pub error: bool,
}

fn error(node: Option<&str>, why: String) -> Finding {
    Finding { node: node.map(String::from), why, error: true }
}

fn warning(node: Option<&str>, why: String) -> Finding {
    Finding { node: node.map(String::from), why, error: false }
}

/// Where a container's skill is, relative to the repo root.
fn skill_path(place: &Place, name: &str) -> String {
    format!("{}skills/{name}/SKILL.md", place.canvas_dir)
}

/// Everything wrong with a canvas, errors first. Errors: the schema's (`check_canvas`); a node a
/// scene has and a source must not (A17); per container, a template that cannot be used or draws
/// what only segment 3 can, a text diagram outside the repo or not readable, a `class` that is
/// not one of the seven. Warnings: a `class` the entry table has no row for, the canvas
/// directory not registered (or another one), a skill not there, the repo bound to no project.
/// `skills` says whether a file (relative to the repo root) is there. `read`: the entry table as
/// `read_table` gave it; one that is there but cannot be read is one warning, not also「没有入口表」.
pub fn check_all(place: &Place, bundle: &Bundle, read: Result<Option<&Table>, &Bad>, skills: &dyn Fn(&str) -> bool) -> Vec<Finding> {
    let mut out = Vec::new();
    let table = read.ok().flatten();
    match serde_json::from_str::<Value>(&bundle.source.text) {
        Ok(doc) => out.extend(check_canvas(&doc).into_iter().map(|why| error(None, why))),
        Err(e) => {
            let unread = read.err().map(table_finding);
            return std::iter::once(error(None, format!("第 {} 行第 {} 列读不懂", e.line(), e.column()))).chain(unread).collect();
        }
    }
    // A source that has the schema's faults may not read as a canvas at all; they are said above.
    if let Ok(source) = Canvas::parse(&bundle.source.text) {
        for node in &source.nodes {
            if let Some(role @ ("lane" | "card" | "diagram")) = node.role() {
                out.push(error(Some(&node.id), format!("源文件里不该有推导出来的节点（{role}）：画布上不画它")));
                continue;
            }
            // A container whose `rapp` is wrong is one of the schema's faults.
            if let Ok(Some(f)) = frame_of(node) {
                frame_findings(place, bundle, table, skills, &f, &mut out);
            }
        }
    }
    match read {
        // There, but not readable: said once, not also as missing.
        Err(b) => out.push(table_finding(b)),
        Ok(None) => out.push(warning(None, "没有入口表（CONTEXT.md），画布目录和数据从哪来都没登记：先 rapp ctx init".into())),
        Ok(Some(t)) => match rapp_ctx::canvas_dir_in(t) {
            None => out.push(warning(None, "入口表里没有登记画布目录".into())),
            Some(d) if d != place.canvas_dir => out.push(warning(None, format!("入口表里登记的画布目录是 {d}，这张画布不在那里"))),
            Some(_) => {}
        },
    }
    if place.project.is_none() {
        out.push(warning(None, "这个仓库还没绑到项目上：rapp ctx here <项目>".into()));
    }
    // Stable: in each group, in the order found.
    out.sort_by_key(|f| !f.error);
    out
}

fn frame_findings(place: &Place, bundle: &Bundle, table: Option<&Table>, skills: &dyn Fn(&str) -> bool, f: &Frame, out: &mut Vec<Finding>) {
    let id = Some(f.id.as_str());
    match &f.source {
        Source::File(path) => {
            if !matches!(bundle.files.get(path), Some(Some(_))) {
                if let Err(e) = read_text(&place.repo, path, FILE_MAX) {
                    out.push(error(id, format!("文本图 {path} {}", load_why(&e))));
                }
            }
        }
        Source::Gather(g) => {
            let mut classes = BTreeSet::new();
            for c in &g.class {
                if class_of(c).is_some() {
                    classes.insert(c.clone());
                } else {
                    out.push(error(id, format!("source.gather.class 里的 {c} 不认识：只能是 code、issues、tickets、wiki、notes、canvas、other")));
                }
            }
            match resolve(&f.template, &bundle.templates, &bundle.unreadable, &f.params) {
                Err(e) => out.push(error(id, e.to_string())),
                Ok(t) => {
                    if t.structure != "none" || matches!(t.x, Axis::Cards) || matches!(t.y, Axis::Cards) {
                        out.push(error(id, format!("模板 {} 画的这种图第 3 段才支持", f.template)));
                    }
                    classes.extend(t.needs.class.iter().filter(|c| class_of(c).is_some()).cloned());
                }
            }
            if let Some(t) = table {
                for c in classes {
                    if !t.entries.iter().any(|e| e.class == class_of(&c)) {
                        out.push(warning(id, format!("入口表里没有 class: {c} 的一行，这个容器的数据从哪来还没登记")));
                    }
                }
            }
        }
    }
    if let Some(name) = &f.skill {
        let path = skill_path(place, name);
        if !skills(&path) {
            out.push(warning(id, format!("技能 {name} 找不到：{path}")));
        }
    }
}

/// The repo's entry table: none without a `CONTEXT.md`.
pub fn read_table(repo: &Path) -> Result<Option<Table>, Bad> {
    match std::fs::read_to_string(repo.join("CONTEXT.md")) {
        Ok(text) => parse(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Bad { line: 1, why: "读不出来".into() }),
    }
}

/// A `CONTEXT.md` that cannot be read, as a warning: the canvas is not wrong for it.
pub fn table_finding(b: &Bad) -> Finding {
    warning(None, format!("CONTEXT.md 第 {} 行：{}", b.line, b.why))
}

/// Whether `rel` is a file inside the repo.
pub fn has_file(repo: &Path, rel: &str) -> bool {
    inside(repo, rel).is_ok_and(|p| p.is_file())
}

/// What `rules` says of one container.
struct FrameRules {
    frame: Frame,
    source: Value,
    data: String,
    /// The name, its path and its text (none when it is not there).
    skill: Option<(String, String, Option<String>)>,
}

fn frame_rules(place: &Place, source: &Canvas, skill_text: &dyn Fn(&str) -> Option<String>) -> Vec<FrameRules> {
    let mut out = Vec::new();
    for node in &source.nodes {
        let Ok(Some(frame)) = frame_of(node) else { continue };
        let src = node.ext().and_then(|e| e.get("source")).cloned().unwrap_or(Value::Null);
        let skill = frame.skill.as_ref().map(|name| {
            let path = skill_path(place, name);
            let text = skill_text(&path);
            (name.clone(), path, text)
        });
        out.push(FrameRules { data: data_line(&frame.source, &src), frame, source: src, skill });
    }
    out
}

/// Where a container's data comes from, in one line: `class issues · kind item · 只要项目层`.
fn data_line(source: &Source, raw: &Value) -> String {
    let g = match source {
        Source::File(path) => return format!("文本图 {path}"),
        Source::Gather(g) => g,
    };
    let mut parts = Vec::new();
    if !g.class.is_empty() {
        parts.push(format!("class {}", g.class.join("、")));
    }
    if !g.kind.is_empty() {
        parts.push(format!("kind {}", g.kind.join("、")));
    }
    if let Some(k) = &g.key {
        parts.push(format!("key {k}"));
    }
    for (field, values) in &g.where_ {
        let vs: Vec<String> = values.iter().map(rapp_canvas::template::canon).collect();
        parts.push(format!("{field} 是 {}", vs.join("、")));
    }
    match g.layers.iter().map(String::as_str).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().as_slice() {
        ["project"] => parts.push("只要项目层".into()),
        ["personal"] => parts.push("只要个人层".into()),
        _ => {}
    }
    if let Some(last) = raw.get("gather").and_then(|g| g.get("last")).and_then(Value::as_str) {
        parts.push(format!("最近 {last}"));
    }
    if parts.is_empty() { "所有记录".into() } else { parts.join(" · ") }
}

/// Drops control characters but keeps tabs: a skill's text is shown as it is written.
fn shown(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\t').collect()
}

/// For the Host to read (§11): each container's id, label and template, its `rules`, where its
/// data comes from, and its skill's path with the whole `SKILL.md` indented two spaces.
/// `skill_text` reads a file relative to the repo root.
pub fn rules_text(place: &Place, source: &Canvas, skill_text: &dyn Fn(&str) -> Option<String>) -> String {
    let frames = frame_rules(place, source, skill_text);
    if frames.is_empty() {
        return "画布上还没有容器\n".into();
    }
    let blocks: Vec<String> = frames
        .iter()
        .map(|r| {
            let f = &r.frame;
            let head = if f.label.is_empty() { plain(&f.id) } else { format!("{} {}", plain(&f.id), plain(&f.label)) };
            let mut s = format!("{head}（{}）\n", plain(&f.template));
            s.push_str(&format!("要求：{}\n", f.rules.as_deref().map_or_else(|| "（没写）".into(), plain)));
            s.push_str(&format!("数据：{}\n", plain(&r.data)));
            match &r.skill {
                None => {}
                Some((_, path, None)) => s.push_str(&format!("技能：{}（找不到）\n", plain(path))),
                Some((_, path, Some(text))) => {
                    s.push_str(&format!("技能：{}\n", plain(path)));
                    for line in text.lines() {
                        let line = shown(line);
                        if line.is_empty() {
                            s.push('\n');
                        } else {
                            s.push_str(&format!("  {line}\n"));
                        }
                    }
                }
            }
            s
        })
        .collect();
    blocks.join("\n")
}

/// `rules_text` as JSON: `{"frames": [{"id", "label", "template", "source", "rules", "skill"}]}`,
/// `skill` being `{"name", "path", "text"}` (`text` null when not there) or null.
pub fn rules_json(place: &Place, source: &Canvas, skill_text: &dyn Fn(&str) -> Option<String>) -> Value {
    let frames: Vec<Value> = frame_rules(place, source, skill_text)
        .into_iter()
        .map(|r| {
            let skill = r.skill.map(|(name, path, text)| json!({"name": name, "path": path, "text": text}));
            json!({"id": r.frame.id, "label": r.frame.label, "template": r.frame.template, "source": r.source,
                   "rules": r.frame.rules, "skill": skill})
        })
        .collect();
    json!({ "frames": frames })
}

/// `rapp canvas check`: one line a finding, errors first; exit 1 with an error, 0 otherwise.
pub(super) fn check(env: &Env, file: &str) -> ! {
    let out = &env.out;
    let place = env.locate(file);
    let bundle = load(&place.repo, &place.rel).unwrap_or_else(|e| out.fail("failed", &format!("{}：{}", plain(file), load_why(&e)), None));
    let table = read_table(&place.repo);
    let found = check_all(&place, &bundle, table.as_ref().map(Option::as_ref), &|p| has_file(&place.repo, p));
    let errors = found.iter().any(|f| f.error);
    if out.json {
        let list = |error: bool| -> Vec<Value> {
            found.iter().filter(|f| f.error == error).map(|f| json!({"node": f.node, "why": f.why})).collect()
        };
        println!("{}", json!({"ok": !errors, "errors": list(true), "warnings": list(false)}));
    } else if found.is_empty() {
        println!("画布没问题");
    } else {
        for f in &found {
            let kind = if f.error { "错误" } else { "提醒" };
            match &f.node {
                Some(n) => println!("{kind}：{}：{}", plain(n), plain(&f.why)),
                None => println!("{kind}：{}", plain(&f.why)),
            }
        }
    }
    let _ = std::io::stdout().flush();
    std::process::exit(i32::from(errors))
}

/// `rapp canvas rules`.
pub(super) fn rules(env: &Env, file: &str) -> ! {
    let (place, _, source) = open(env, file);
    let read = |p: &str| read_text(&place.repo, p, FILE_MAX).ok();
    if env.out.json {
        env.out.ok(rules_json(&place, &source, &read), "")
    }
    let text = rules_text(&place, &source, &read);
    env.out.ok(Value::Null, text.trim_end_matches('\n'))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    pub(in crate::canvas) const PROGRESS: &str =
        include_str!("../../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const SKILL: &str = "---\nname: gather-issues\n---\n把工单的状态推成 item。\n\n只推项目层。\n";
    const CANVAS_ROW: &str = "  - use: 画布\n    class: canvas\n    kind: dir\n    where: canvas/\n";
    const ISSUES_ROW: &str = "  - use: 工作项\n    class: issues\n    kind: api\n    where: https://issues.example.com/api\n";

    /// A repo with the example canvas, its skill, and a `CONTEXT.md` that registers the canvas
    /// directory and, with `issues`, where the work items come from.
    pub(in crate::canvas) fn fake_repo(issues: bool) -> (tempfile::TempDir, Place) {
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().to_path_buf();
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("canvas/skills/gather-issues")).unwrap();
        std::fs::write(repo.join("canvas/skills/gather-issues/SKILL.md"), SKILL).unwrap();
        std::fs::write(repo.join("canvas/progress.canvas"), PROGRESS).unwrap();
        let rows = if issues { format!("{CANVAS_ROW}{ISSUES_ROW}") } else { CANVAS_ROW.to_string() };
        std::fs::write(repo.join("CONTEXT.md"), format!("---\nentries:\n{rows}---\n")).unwrap();
        let place = Place { repo, rel: "canvas/progress.canvas".into(), canvas_dir: "canvas/".into(), project: Some("rapp".into()) };
        (t, place)
    }

    fn findings(place: &Place) -> Vec<Finding> {
        let bundle = rapp_canvas::fs::load(&place.repo, &place.rel).unwrap();
        check_all(place, &bundle, read_table(&place.repo).as_ref().map(Option::as_ref), &|p| has_file(&place.repo, p))
    }

    /// Rewrites the example's container `c2` with `f` and saves it.
    fn with_c2(place: &Place, f: impl FnOnce(&mut Value)) {
        let mut doc: Value = serde_json::from_str(PROGRESS).unwrap();
        f(&mut doc["nodes"][1]);
        std::fs::write(place.repo.join(&place.rel), serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    }

    fn errors(fs: &[Finding]) -> Vec<&Finding> {
        fs.iter().filter(|f| f.error).collect()
    }

    #[test]
    fn check_clean_example() {
        let (_t, place) = fake_repo(true);
        assert_eq!(findings(&place), vec![]);

        let (_t, place) = fake_repo(false);
        let got = findings(&place);
        assert_eq!(
            got,
            vec![Finding { node: Some("c2".into()), why: "入口表里没有 class: issues 的一行，这个容器的数据从哪来还没登记".into(), error: false }]
        );
    }

    #[test]
    fn check_reports_errors() {
        let (_t, place) = fake_repo(true);
        with_c2(&place, |n| n["rapp"]["template"] = json!("nope"));
        let got = findings(&place);
        let e = errors(&got);
        assert_eq!(e.len(), 1, "{got:?}");
        assert_eq!(e[0].node.as_deref(), Some("c2"));
        assert!(e[0].why.contains("没有叫 nope 的模板"), "{}", e[0].why);

        with_c2(&place, |n| n["rapp"]["source"]["gather"]["class"] = json!(["board"]));
        let got = findings(&place);
        let e = errors(&got);
        assert_eq!(e.len(), 1, "{got:?}");
        assert_eq!(e[0].node.as_deref(), Some("c2"));
        assert!(e[0].why.contains("board"), "{}", e[0].why);

        with_c2(&place, |n| {
            n["rapp"]["template"] = json!("mermaid");
            n["rapp"]["source"] = json!({"file": "../x.mmd"});
        });
        let got = findings(&place);
        let e = errors(&got);
        assert_eq!(e.len(), 1, "{got:?}");
        assert_eq!((e[0].node.as_deref(), e[0].why.as_str()), (Some("c2"), "文本图 ../x.mmd 不在这个仓库里"));

        with_c2(&place, |n| {
            n["rapp"]["template"] = json!("mermaid");
            n["rapp"]["source"] = json!({"file": "docs/none.mmd"});
        });
        let e = findings(&place);
        assert_eq!(errors(&e)[0].why, "文本图 docs/none.mmd 没有这个文件");

        std::fs::create_dir_all(place.repo.join("canvas/templates")).unwrap();
        std::fs::write(place.repo.join("canvas/templates/grid.yaml"), "id: grid\nv: 1\nlayout: { structure: matrix }\n").unwrap();
        with_c2(&place, |n| n["rapp"]["template"] = json!("grid"));
        let got = findings(&place);
        let e = errors(&got);
        assert_eq!(e.len(), 1, "{got:?}");
        assert_eq!((e[0].node.as_deref(), e[0].why.as_str()), (Some("c2"), "模板 grid 画的这种图第 3 段才支持"));

        with_c2(&place, |n| n["rapp"]["skill"] = json!("none"));
        let got = findings(&place);
        assert_eq!(errors(&got).len(), 0, "{got:?}");
        assert_eq!(
            got,
            vec![Finding { node: Some("c2".into()), why: "技能 none 找不到：canvas/skills/none/SKILL.md".into(), error: false }]
        );

        // A scene's node in the source (A17), and a fault of the schema: errors, before the warnings.
        let mut doc: Value = serde_json::from_str(PROGRESS).unwrap();
        doc["nodes"].as_array_mut().unwrap().push(json!({"id": "c2/r/x", "type": "text", "x": 0, "y": 0, "width": 1, "height": 1,
            "text": "x", "rapp": {"v": 1, "role": "card", "frame": "c2", "record": "x", "data": {}}}));
        doc["nodes"][2]["color"] = json!("9");
        std::fs::write(place.repo.join(&place.rel), serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        let unbound = Place { project: None, ..place };
        let got = findings(&unbound);
        assert_eq!(
            got,
            vec![
                Finding { node: None, why: "节点 t1：color 要是 1 到 6，或者 #rrggbb 这样的颜色".into(), error: true },
                Finding { node: Some("c2/r/x".into()), why: "源文件里不该有推导出来的节点（card）：画布上不画它".into(), error: true },
                Finding { node: None, why: "这个仓库还没绑到项目上：rapp ctx here <项目>".into(), error: false },
            ]
        );
    }

    #[test]
    fn check_reads_the_entry_table() {
        let (_t, place) = fake_repo(true);
        std::fs::write(place.repo.join("CONTEXT.md"), format!("---\nentries:\n{ISSUES_ROW}---\n")).unwrap();
        assert_eq!(findings(&place), vec![Finding { node: None, why: "入口表里没有登记画布目录".into(), error: false }]);
        std::fs::write(place.repo.join("CONTEXT.md"), format!("---\nentries:\n{}{ISSUES_ROW}---\n", CANVAS_ROW.replace("canvas/", "docs/canvas"))).unwrap();
        assert_eq!(findings(&place), vec![Finding { node: None, why: "入口表里登记的画布目录是 docs/canvas/，这张画布不在那里".into(), error: false }]);
        std::fs::remove_file(place.repo.join("CONTEXT.md")).unwrap();
        assert_eq!(
            findings(&place),
            vec![Finding { node: None, why: "没有入口表（CONTEXT.md），画布目录和数据从哪来都没登记：先 rapp ctx init".into(), error: false }]
        );
        let bad = Finding { node: None, why: "CONTEXT.md 第 3 行：x".into(), error: false };
        assert_eq!(table_finding(&rapp_ctx::table::Bad { line: 3, why: "x".into() }), bad);
        // One that is there but cannot be read is said once, not also as missing.
        std::fs::write(place.repo.join("CONTEXT.md"), format!("---\nentries:\n{}---\n", CANVAS_ROW.replace("class: canvas", "class: board"))).unwrap();
        let got = findings(&place);
        assert!(got.len() == 1 && got[0].why.starts_with("CONTEXT.md 第 ") && !got[0].error, "{got:?}");
        let _ = Path::new("");
    }

    #[test]
    fn check_of_a_broken_source() {
        let (_t, place) = fake_repo(true);
        std::fs::write(place.repo.join(&place.rel), "{\n  \"nodes\": [\n    oops\n  ]\n}").unwrap();
        assert_eq!(findings(&place), vec![Finding { node: None, why: "第 3 行第 5 列读不懂".into(), error: true }]);
    }

    #[test]
    fn rules_lists_each_frame() {
        let (_t, place) = fake_repo(true);
        let source = Canvas::parse(PROGRESS).unwrap();
        let read = |p: &str| rapp_canvas::fs::read_text(&place.repo, p, rapp_canvas::fs::FILE_MAX).ok();
        let text = rules_text(&place, &source, &read);
        assert_eq!(
            text,
            "c1 谁在何时交付（lanes）\n\
             要求：每做完一件事推一条 delivery，带上会话编号。\n\
             数据：kind delivery、milestone · 最近 30d\n\
             \n\
             c2 0.16 的工作项（board）\n\
             要求：工作项的状态变了，用同一个 key 再推一条 item。\n\
             数据：class issues · kind item · 只要项目层\n\
             技能：canvas/skills/gather-issues/SKILL.md\n\
             \x20\x20---\n\
             \x20\x20name: gather-issues\n\
             \x20\x20---\n\
             \x20\x20把工单的状态推成 item。\n\
             \n\
             \x20\x20只推项目层。\n"
        );
        let j = rules_json(&place, &source, &read);
        let frames = j["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0]["id"], "c1");
        assert_eq!(frames[0]["skill"], Value::Null);
        assert_eq!(frames[0]["rules"], "每做完一件事推一条 delivery，带上会话编号。");
        assert_eq!(frames[0]["source"]["gather"]["last"], "30d");
        assert_eq!(
            frames[1],
            json!({"id": "c2", "label": "0.16 的工作项", "template": "board",
                   "source": {"gather": {"layers": ["project"], "class": ["issues"], "kind": ["item"]}},
                   "rules": "工作项的状态变了，用同一个 key 再推一条 item。",
                   "skill": {"name": "gather-issues", "path": "canvas/skills/gather-issues/SKILL.md", "text": SKILL}})
        );

        // A missing skill, no rules, a text diagram, nothing in the filter.
        let c: Canvas = serde_json::from_value(json!({"nodes": [
            {"id": "c1", "type": "group", "x": 0, "y": 0, "width": 9, "height": 9, "label": "架构",
             "rapp": {"v": 1, "role": "frame", "template": "mermaid", "source": {"file": "docs/a.mmd"}, "skill": "gone"}},
            {"id": "c2", "type": "group", "x": 0, "y": 0, "width": 9, "height": 9,
             "rapp": {"v": 1, "role": "frame", "template": "lanes", "source": {"gather": {"layers": ["personal"], "key": "k:1"}}}},
            {"id": "c3", "type": "group", "x": 0, "y": 0, "width": 9, "height": 9,
             "rapp": {"v": 1, "role": "frame", "template": "lanes", "source": {"gather": {}}}}
        ]}))
        .unwrap();
        assert_eq!(
            rules_text(&place, &c, &read),
            "c1 架构（mermaid）\n要求：（没写）\n数据：文本图 docs/a.mmd\n技能：canvas/skills/gone/SKILL.md（找不到）\n\n\
             c2（lanes）\n要求：（没写）\n数据：key k:1 · 只要个人层\n\n\
             c3（lanes）\n要求：（没写）\n数据：所有记录\n"
        );
        assert_eq!(rules_json(&place, &c, &read)["frames"][0]["skill"], json!({"name": "gone", "path": "canvas/skills/gone/SKILL.md", "text": null}));
        let empty = Canvas::parse(super::super::EMPTY).unwrap();
        assert_eq!(rules_text(&place, &empty, &read), "画布上还没有容器\n");
    }
}
