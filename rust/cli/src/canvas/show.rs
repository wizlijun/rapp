//! `rapp canvas show` and `export` (canvas spec §11, §12): the scene of a canvas from this
//! device's records of its project, and one container of it in a public format.

use std::io::Write;
use std::path::Path;

use rapp_canvas::bundle::Bundle;
use rapp_canvas::export::{export, Format};
use rapp_canvas::template::{resolve, Axis};
use rapp_canvas::{derive, frame_of, Canvas, Derived, Input, Problem, Rec, Source};
use serde_json::{json, Value};

use super::{now, open, write_back, Env, Place};
use crate::gather::{long_time, ls_call, NO_SERVICE};
use crate::ipc::Gone;
use crate::say::plain;

/// The scene of the canvas for its project's records; without a project, `scope` is empty and
/// there are no cards.
pub fn scene_for(place: &Place, bundle: &Bundle, records: &[Rec], now: u64, at: Option<u64>) -> Derived {
    derive(&Input { bundle, records, scope: place.project.as_deref().unwrap_or(""), now, at })
}

/// A scene as `show` prints and saves it.
pub fn scene_text(scene: &Canvas) -> String {
    format!("{}\n", serde_json::to_string_pretty(&scene.to_value()).expect("a canvas is plain JSON"))
}

pub fn save_scene(path: &Path, scene: &Canvas) -> std::io::Result<()> {
    write_back(path, &scene_text(scene))
}

/// Whether the container's template lets it go out as `fmt` (A19): Markdown and CSV always; a
/// Mermaid `kanban` or `timeline` when the template's `export` lists it and the across axis
/// fits (lanes for a kanban, time for a timeline). Said before any record is fetched: a node that
/// is not a container, and a text diagram's container, are refused as `export` would. A container
/// whose template cannot be used passes: the derivation says what is wrong with it.
pub fn export_ok(source: &Canvas, bundle: &Bundle, frame: &str, fmt: Format) -> Result<(), String> {
    let f = match source.node(frame).map(frame_of) {
        Some(Ok(Some(f))) => f,
        Some(Err(why)) => return Err(format!("{}：{}", plain(frame), plain(&why))),
        _ => return Err(format!("没有叫 {} 的容器", plain(frame))),
    };
    if matches!(f.source, Source::File(_)) {
        return Err("这个容器没有卡片可导出".into());
    }
    if matches!(fmt, Format::Markdown | Format::Csv) {
        return Ok(());
    }
    let Ok(t) = resolve(&f.template, &bundle.templates, &bundle.unreadable, &f.params) else { return Ok(()) };
    let word = fmt.word();
    if !t.export.iter().any(|e| e == word) {
        let mut can: Vec<&str> = t.export.iter().map(String::as_str).filter(|e| Format::parse(e).is_ok()).collect();
        for always in ["markdown", "csv"] {
            if !can.contains(&always) {
                can.push(always);
            }
        }
        return Err(format!("模板 {} 不导出 {word}，能导出：{}", f.template, can.join("、")));
    }
    match (fmt, &t.x) {
        (Format::MermaidKanban, Axis::Category { .. }) | (Format::MermaidTimeline, Axis::Time { .. }) => Ok(()),
        (Format::MermaidKanban, _) => Err("看板只能从按栏分的容器导出".into()),
        _ => Err("时间线只能从按时间排的容器导出".into()),
    }
}

/// The records of a `gather_ls` reply.
fn reply_records(r: &Value) -> Vec<Rec> {
    r["records"].as_array().into_iter().flatten().filter_map(|v| v.as_object().cloned()).collect()
}

/// The project's records as this device has them, what to tell about them, and the exit code
/// that goes with it (A21): 3 when the local service is not there, 0 when the repo is bound to no
/// project; either way there are no records.
struct Fetched {
    records: Vec<Rec>,
    notes: Vec<String>,
    code: i32,
}

async fn fetch(place: &Place) -> Fetched {
    let none = |note: String, code| Fetched { records: vec![], notes: vec![note], code };
    let Some(project) = &place.project else {
        return none("这个仓库还没绑到项目上，场景里没有卡片：rapp ctx here <项目>".into(), 0);
    };
    match ls_call(Some(project)).await {
        Ok(r) if r["ok"] == true => {
            let notes = if r["from"] == "local" { vec!["连不上中心服务，用的是本机有的记录".to_string()] } else { vec![] };
            Fetched { records: reply_records(&r), notes, code: 0 }
        }
        Ok(r) => none(format!("没取到记录：{}。场景里没有卡片", plain(r["error"].as_str().unwrap_or(""))), 1),
        Err(Gone) => none(format!("{NO_SERVICE}，场景里没有卡片"), 3),
    }
}

fn problem_line(p: &Problem) -> String {
    match &p.node {
        Some(n) => format!("{}：{}", plain(n), plain(&p.why)),
        None => plain(&p.why),
    }
}

/// `rapp canvas show`: the scene on stdout, or saved to `-o`; notes and problems on stderr.
pub(super) async fn show(env: &Env, file: &str, at: Option<u64>, to: Option<&str>) -> ! {
    let out = &env.out;
    let (place, bundle, _) = open(env, file);
    let got = fetch(&place).await;
    let d = scene_for(&place, &bundle, &got.records, now(), at);
    for n in &got.notes {
        eprintln!("{n}");
    }
    for p in &d.problems {
        eprintln!("{}", problem_line(p));
    }
    match to {
        None => print!("{}", scene_text(&d.scene)),
        Some(o) => {
            if save_scene(&env.cwd.join(o), &d.scene).is_err() {
                out.fail("failed", &format!("{} 写不进去", plain(o)), None);
            }
            if out.json {
                println!("{}", json!({"ok": true, "file": o}));
            } else {
                eprintln!("已存到 {}", plain(o));
            }
        }
    }
    let _ = std::io::stdout().flush();
    std::process::exit(got.code)
}

/// `rapp canvas export`: one container of the scene in a public format, on stdout.
pub(super) async fn export_frame(env: &Env, file: &str, frame: &str, fmt: &str) -> ! {
    let out = &env.out;
    let fmt = Format::parse(fmt).unwrap_or_else(|e| out.fail("unsupported", &e, None));
    let (place, bundle, source) = open(env, file);
    if let Err(e) = export_ok(&source, &bundle, frame, fmt) {
        out.fail("failed", &e, None);
    }
    let got = fetch(&place).await;
    match got.code {
        0 => {}
        3 => out.fail("not_running", NO_SERVICE, None),
        _ => out.fail("failed", &got.notes.join("\n"), None),
    }
    for n in &got.notes {
        eprintln!("{n}");
    }
    let d = scene_for(&place, &bundle, &got.records, now(), None);
    if let Some(p) = d.problems.iter().find(|p| p.node.as_deref() == Some(frame)) {
        out.fail("failed", &problem_line(p), None);
    }
    let text = export(&d.scene, frame, fmt, &long_time).unwrap_or_else(|e| out.fail("failed", &plain(&e), None));
    out.ok(json!({"format": fmt.word(), "text": text}), text.trim_end_matches('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::check::tests::{fake_repo, PROGRESS};
    use rapp_canvas::fs::load;
    use rapp_canvas::schema::check_canvas;
    use serde_json::json;

    const RECORDS: &str = include_str!("../../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");
    /// After every example record, within `c1`'s 30 days.
    const NOW: u64 = 1_797_200_000;

    fn records() -> Vec<Rec> {
        RECORDS
            .lines()
            .enumerate()
            .map(|(i, l)| {
                let mut r: Rec = serde_json::from_str(l).unwrap();
                r.insert("seq".into(), json!(i + 1));
                r
            })
            .collect()
    }

    fn role<'a>(scene: &'a Canvas, role: &str, frame: &str) -> Vec<&'a rapp_canvas::Node> {
        scene.nodes.iter().filter(|n| n.role() == Some(role) && n.ext().unwrap()["frame"] == frame).collect()
    }

    #[test]
    fn show_output_passes_canvas_schema_rules() {
        let (t, place) = fake_repo(true);
        let bundle = load(&place.repo, &place.rel).unwrap();
        let d = scene_for(&place, &bundle, &records(), NOW, None);
        assert_eq!(d.problems, vec![]);
        assert!(!role(&d.scene, "card", "c1").is_empty() && !role(&d.scene, "card", "c2").is_empty());
        assert_eq!(check_canvas(&d.scene.to_value()), Vec::<String>::new());
        // Acceptance 7: no `live` in what `show` gives.
        assert!(d.scene.nodes.iter().all(|n| n.ext().is_none_or(|e| !e.contains_key("live"))));

        let path = t.path().join("out/scene.canvas");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        save_scene(&path, &d.scene).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, format!("{}\n", serde_json::to_string_pretty(&d.scene.to_value()).unwrap()));
        assert_eq!(scene_text(&d.scene), text);
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(check_canvas(&back), Vec::<String>::new());
    }

    #[test]
    fn show_without_project_has_no_cards() {
        let (_t, place) = fake_repo(true);
        let place = Place { project: None, ..place };
        let bundle = load(&place.repo, &place.rel).unwrap();
        let d = scene_for(&place, &bundle, &records(), NOW, None);
        assert!(d.scene.nodes.iter().all(|n| n.role() != Some("card")));
        let xs = role(&d.scene, "lane", "c2");
        assert_eq!(xs.len(), 4);
        assert!(xs.iter().all(|n| n.ext().unwrap()["axis"] == "x" && n.ext().unwrap()["data"]["count"] == 0));
        assert!(role(&d.scene, "lane", "c1").iter().all(|n| n.ext().unwrap()["axis"] != "y"));
    }

    #[test]
    fn export_keeps_to_the_template() {
        let (_t, place) = fake_repo(true);
        let bundle = load(&place.repo, &place.rel).unwrap();
        let source = Canvas::parse(PROGRESS).unwrap();
        let ok = |frame: &str, fmt: &str| export_ok(&source, &bundle, frame, Format::parse(fmt).unwrap());
        assert_eq!(ok("c1", "mermaid-timeline"), Ok(()));
        assert_eq!(ok("c1", "csv"), Ok(()));
        assert_eq!(ok("c1", "markdown"), Ok(()));
        assert_eq!(ok("c1", "mermaid-kanban"), Err("模板 lanes 不导出 mermaid-kanban，能导出：mermaid-timeline、csv、markdown".into()));
        assert_eq!(ok("c2", "mermaid-kanban"), Ok(()));
        assert_eq!(ok("c2", "csv"), Ok(()));
        assert_eq!(ok("c2", "mermaid-timeline"), Err("模板 board 不导出 mermaid-timeline，能导出：mermaid-kanban、markdown、csv".into()));
        // Refused before any record is fetched: no such container, or one with no cards.
        assert_eq!(ok("c9", "csv"), Err("没有叫 c9 的容器".into()));
        assert_eq!(ok("t1", "markdown"), Err("没有叫 t1 的容器".into()));
        let mut doc: Value = serde_json::from_str(PROGRESS).unwrap();
        doc["nodes"][0]["rapp"]["source"] = json!({"file": "docs/a.mmd"});
        let diagram: Canvas = serde_json::from_value(doc).unwrap();
        assert_eq!(export_ok(&diagram, &bundle, "c1", Format::Csv), Err("这个容器没有卡片可导出".into()));

        // A template that lists a format its axes cannot give.
        let mut b = bundle.clone();
        b.templates.insert("templates/odd.yaml".into(), "id: odd\nv: 1\nlayout: { x: { time: at }, structure: none }\nexport: [mermaid-kanban]\n".into());
        let mut doc: Value = serde_json::from_str(PROGRESS).unwrap();
        doc["nodes"][1]["rapp"]["template"] = json!("odd");
        let odd: Canvas = serde_json::from_value(doc).unwrap();
        assert_eq!(export_ok(&odd, &b, "c2", Format::MermaidKanban), Err("看板只能从按栏分的容器导出".into()));
    }

    #[test]
    fn export_leaves_out_folded_cards() {
        let (_t, place) = fake_repo(true);
        let mut doc: Value = serde_json::from_str(PROGRESS).unwrap();
        doc["nodes"][0]["rapp"]["params"] = json!({"limits": {"cards": 1}});
        std::fs::write(place.repo.join(&place.rel), serde_json::to_string(&doc).unwrap()).unwrap();
        let bundle = load(&place.repo, &place.rel).unwrap();
        let d = scene_for(&place, &bundle, &records(), NOW, None);
        assert!(d.scene.node("c1/more").is_some());
        let csv = rapp_canvas::export::export(&d.scene, "c1", Format::Csv, &|_| String::new()).unwrap();
        assert_eq!(csv.lines().count(), 2, "{csv}");
        assert!(!csv.contains('+'), "{csv}");
    }

    #[test]
    fn records_of_a_reply() {
        let r = json!({"ok": true, "from": "local", "records": [{"id": "a"}, 3, {"id": "b"}]});
        let got = reply_records(&r);
        assert_eq!(got.iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), vec![json!("a"), json!("b")]);
    }
}
