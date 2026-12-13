//! The second segment's exports (canvas spec §12, A19): one container of a scene as a Mermaid
//! `kanban` or `timeline`, a Markdown table or CSV. Only the scene is read (A9): a card's lanes
//! are the lane heads whose `rapp.value` its `data.lane` names, and its texts and times are its
//! `rapp.data`.

use std::cmp::Ordering;

use serde_json::{Map, Value};

use crate::derive::civil;
use crate::doc::{Canvas, Node};
use crate::template::canon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    MermaidKanban,
    MermaidTimeline,
    Markdown,
    Csv,
}

impl Format {
    pub fn parse(s: &str) -> Result<Format, String> {
        match s {
            "mermaid-kanban" => Ok(Format::MermaidKanban),
            "mermaid-timeline" => Ok(Format::MermaidTimeline),
            "markdown" => Ok(Format::Markdown),
            "csv" => Ok(Format::Csv),
            _ => Err("这种格式第 2 段还不能导出".into()),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Format::MermaidKanban => "mermaid-kanban",
            Format::MermaidTimeline => "mermaid-timeline",
            Format::Markdown => "markdown",
            Format::Csv => "csv",
        }
    }
}

/// One container of a scene in a format. `tz` writes seconds as 「YYYY-MM-DD HH:MM」 for people
/// (Markdown, and the dates of a timeline); CSV writes RFC 3339 in UTC.
pub fn export(scene: &Canvas, frame: &str, fmt: Format, tz: &dyn Fn(u64) -> String) -> Result<String, String> {
    let f = scene.nodes.iter().find(|n| n.id == frame && n.role() == Some("frame")).ok_or_else(|| format!("没有叫 {frame} 的容器"))?;
    let ext = f.ext().expect("a frame has rapp");
    let data = ext.get("data").and_then(Value::as_object);
    let is_file = ext.get("source").and_then(|s| s.get("file")).is_some();
    if is_file || data.is_some_and(|d| d.contains_key("error")) {
        return Err("这个容器没有卡片可导出".into());
    }
    let t = Table::of(scene, frame);
    match fmt {
        Format::Markdown => Ok(markdown(&t, tz)),
        Format::Csv => Ok(csv(&t)),
        Format::MermaidKanban => kanban(&t),
        Format::MermaidTimeline => {
            let time = data.and_then(|d| d.get("x")).and_then(|x| x.get("axis")).and_then(Value::as_str) == Some("time");
            if !time {
                return Err("时间线只能从按时间排的容器导出".into());
            }
            let label = f.rest.get("label").and_then(Value::as_str).unwrap_or_default();
            Ok(timeline(&t, label, tz))
        }
    }
}

/// A container's lanes and cards, the cards in row order: across lane, down lane, `at`, record.
struct Table<'a> {
    xs: Vec<&'a str>,
    ys: Vec<&'a str>,
    cards: Vec<Card<'a>>,
}

struct Card<'a> {
    x: Option<usize>,
    y: Option<usize>,
    data: &'a Map<String, Value>,
    record: &'a str,
    key: Option<&'a str>,
}

impl<'a> Table<'a> {
    fn of(scene: &'a Canvas, frame: &str) -> Table<'a> {
        let ext_str = |n: &'a Node, k: &str| n.ext().and_then(|e| e.get(k)).and_then(Value::as_str);
        let mine = |n: &&'a Node| ext_str(n, "frame") == Some(frame);
        let lanes = |axis: &str| -> Vec<(Option<&'a Value>, &'a str)> {
            let heads = scene.nodes.iter().filter(mine).filter(|n| n.role() == Some("lane") && ext_str(n, "axis") == Some(axis));
            let label = |n: &'a Node| n.ext().and_then(|e| e.get("data")).and_then(|d| d.get("label")).and_then(Value::as_str);
            heads.map(|n| (n.ext().and_then(|e| e.get("value")), label(n).unwrap_or_default())).collect()
        };
        let (xl, yl) = (lanes("x"), lanes("y"));
        // The lane whose value the card's `data.lane` names on this axis.
        let lane = |ls: &[(Option<&Value>, &str)], data: &Map<String, Value>, axis: &str| {
            let v = data.get("lane").and_then(|l| l.get(axis))?;
            ls.iter().position(|(head, _)| *head == Some(v))
        };
        let mut cards: Vec<Card> = scene
            .nodes
            .iter()
            .filter(mine)
            .filter(|n| n.role() == Some("card") && ext_str(n, "record").is_some_and(|r| !r.is_empty()))
            .filter_map(|n| {
                let data = n.ext()?.get("data")?.as_object()?;
                let record = ext_str(n, "record")?;
                Some(Card { x: lane(&xl, data, "x"), y: lane(&yl, data, "y"), data, record, key: ext_str(n, "key") })
            })
            .collect();
        cards.sort_by(|a, b| (a.x, a.y, a.at(), a.record).cmp(&(b.x, b.y, b.at(), b.record)));
        let labels = |ls: Vec<(Option<&'a Value>, &'a str)>| ls.into_iter().map(|(_, l)| l).collect();
        Table { xs: labels(xl), ys: labels(yl), cards }
    }

    fn x_of(&self, c: &Card) -> &'a str {
        c.x.map(|i| self.xs[i]).unwrap_or_default()
    }

    fn y_of(&self, c: &Card) -> &'a str {
        c.y.map(|j| self.ys[j]).unwrap_or_default()
    }
}

impl Card<'_> {
    fn text(&self, k: &str) -> Option<&str> {
        self.data.get(k).and_then(Value::as_str)
    }

    fn title(&self) -> &str {
        self.text("title").unwrap_or_default()
    }

    fn at(&self) -> u64 {
        self.data.get("at").and_then(Value::as_u64).unwrap_or(0)
    }

    fn until(&self) -> Option<u64> {
        self.data.get("until").and_then(Value::as_u64)
    }

    fn value(&self) -> Option<String> {
        self.data.get("value").filter(|v| !v.is_null()).map(canon)
    }

    /// The value and its unit, as the card shows them.
    fn amount(&self) -> Option<String> {
        let parts: Vec<String> = self.value().into_iter().chain(self.text("unit").map(String::from)).collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

/// Line breaks as spaces: every format here is one line per card.
fn one_line(s: &str) -> String {
    s.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

fn markdown(t: &Table, tz: &dyn Fn(u64) -> String) -> String {
    type Cell = fn(&Card) -> Option<String>;
    let optional: [(&str, Cell); 3] = [
        ("副标题", |c| c.text("sub").map(String::from)),
        ("角标", |c| c.text("badge").map(String::from)),
        ("数值", |c| c.amount()),
    ];
    let extra: Vec<(&str, Cell)> = optional.into_iter().filter(|(_, get)| t.cards.iter().any(|c| get(c).is_some())).collect();
    let mut head = Vec::new();
    if !t.xs.is_empty() {
        head.push("横轴栏");
    }
    if !t.ys.is_empty() {
        head.push("纵轴栏");
    }
    head.push("标题");
    head.extend(extra.iter().map(|(name, _)| *name));
    head.push("时间");

    let row = |cells: Vec<String>| format!("| {} |\n", cells.iter().map(|c| one_line(c).replace('\\', "\\\\").replace('|', "\\|")).collect::<Vec<_>>().join(" | "));
    let mut out = row(head.iter().map(|h| h.to_string()).collect());
    out.push_str(&row(vec!["---".into(); head.len()]));
    for c in &t.cards {
        let mut cells = Vec::new();
        if !t.xs.is_empty() {
            cells.push(t.x_of(c).to_string());
        }
        if !t.ys.is_empty() {
            cells.push(t.y_of(c).to_string());
        }
        cells.push(c.title().to_string());
        cells.extend(extra.iter().map(|(_, get)| get(c).unwrap_or_default()));
        let when = match c.until() {
            Some(u) => format!("{} – {}", tz(c.at()), tz(u)),
            None => tz(c.at()),
        };
        cells.push(when);
        out.push_str(&row(cells));
    }
    out
}

fn csv(t: &Table) -> String {
    let cell = |s: &str| {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let mut out = String::from("x,y,title,sub,badge,value,unit,at,until,record,key\n");
    for c in &t.cards {
        let cells = [
            t.x_of(c).to_string(),
            t.y_of(c).to_string(),
            c.title().to_string(),
            c.text("sub").unwrap_or_default().to_string(),
            c.text("badge").unwrap_or_default().to_string(),
            c.value().unwrap_or_default(),
            c.text("unit").unwrap_or_default().to_string(),
            rfc3339(c.at()),
            c.until().map(rfc3339).unwrap_or_default(),
            c.record.to_string(),
            c.key.unwrap_or_default().to_string(),
        ];
        out.push_str(&cells.iter().map(|s| cell(s)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

fn kanban(t: &Table) -> Result<String, String> {
    if t.xs.is_empty() {
        return Err("看板只能从按栏分的容器导出".into());
    }
    let name = |s: &str| one_line(s).replace('[', "(").replace(']', ")");
    let mut out = String::from("kanban\n");
    let mut j = 0;
    for (i, lane) in t.xs.iter().enumerate() {
        out.push_str(&format!("  col{}[{}]\n", i + 1, name(lane)));
        for c in t.cards.iter().filter(|c| c.x == Some(i)) {
            j += 1;
            out.push_str(&format!("    card{j}[{}]\n", name(c.title())));
        }
    }
    Ok(out)
}

fn timeline(t: &Table, label: &str, tz: &dyn Fn(u64) -> String) -> String {
    let mut out = format!("timeline\n    title {}\n", one_line(label));
    let by_time = |a: &&Card, b: &&Card| -> Ordering { (a.at(), a.record).cmp(&(b.at(), b.record)) };
    let events = |out: &mut String, mut cards: Vec<&Card>| {
        cards.sort_by(by_time);
        let mut day: Option<String> = None;
        for c in cards {
            let d = tz(c.at()).split_whitespace().next().unwrap_or_default().to_string();
            if day.as_deref() != Some(d.as_str()) {
                if day.is_some() {
                    out.push('\n');
                }
                out.push_str(&format!("        {d}"));
                day = Some(d);
            }
            out.push_str(&format!(" : {}", one_line(c.title()).replace(':', "：")));
        }
        if day.is_some() {
            out.push('\n');
        }
    };
    if t.ys.is_empty() {
        events(&mut out, t.cards.iter().collect());
    } else {
        for (j, lane) in t.ys.iter().enumerate() {
            out.push_str(&format!("    section {}\n", one_line(lane)));
            events(&mut out, t.cards.iter().filter(|c| c.y == Some(j)).collect());
        }
    }
    out
}

/// Seconds as RFC 3339 in UTC: `2026-12-13T09:00:00Z`.
fn rfc3339(t: u64) -> String {
    let t = t as i64;
    let (y, m, d) = civil(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3_600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::{Bundle, SourceFile};
    use crate::derive::{derive, Input};
    use crate::doc::Rec;
    use serde_json::json;
    use std::collections::BTreeMap;

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const RECORDS: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");
    const NOW: u64 = 1_797_164_000;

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

    fn rec(v: serde_json::Value) -> Rec {
        v.as_object().cloned().unwrap()
    }

    /// The example scene, from the example source with `extra` nodes after its own.
    fn scene_with(rs: &[Rec], extra: Vec<serde_json::Value>) -> Canvas {
        let mut doc: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
        doc["nodes"].as_array_mut().unwrap().extend(extra);
        let b = Bundle {
            source: SourceFile { path: "canvas/progress.canvas".into(), text: doc.to_string() },
            templates: BTreeMap::new(),
            files: BTreeMap::new(),
            modified: BTreeMap::new(),
            unreadable: BTreeMap::new(),
        };
        derive(&Input { bundle: &b, records: rs, scope: "rapp", now: NOW, at: None }).scene
    }

    fn scene(rs: &[Rec]) -> Canvas {
        scene_with(rs, Vec::new())
    }

    /// 「YYYY-MM-DD HH:MM」 in UTC.
    fn utc(t: u64) -> String {
        rfc3339(t)[..16].replace('T', " ")
    }

    fn run(c: &Canvas, frame: &str, fmt: &str) -> Result<String, String> {
        export(c, frame, Format::parse(fmt)?, &utc)
    }

    #[test]
    fn board_to_kanban() {
        let out = run(&scene(&records()), "c2", "mermaid-kanban").unwrap();
        assert_eq!(out, "kanban\n  col1[待办]\n    card1[rapp gather 的 4 条命令]\n  col2[进行中]\n    card2[中心服务加 gather]\n  col3[评审]\n  col4[完成]\n");
    }

    #[test]
    fn lanes_to_timeline() {
        let out = run(&scene(&records()), "c1", "mermaid-timeline").unwrap();
        assert!(out.starts_with("timeline\n    title 谁在何时交付\n"), "{out}");
        assert_eq!(
            out,
            "timeline\n    title 谁在何时交付\n\
             \x20   section Mac 上的 Host\n        2026-12-13 : 会话历史第 2 段验收通过\n\
             \x20   section Windows 上的 Host\n        2026-12-13 : Windows 门禁跑通\n\
             \x20   section 你\n        2026-12-13 : 0.16 定方向\n"
        );

        let mut rs = records();
        rs.push(rec(json!({"v": 1, "id": "d-1797158000-01", "at": 1_797_158_000u64, "scope": "rapp", "layer": "project",
                           "kind": "delivery", "title": "a:b", "state": "done", "by": {"name": "你"}})));
        let out = run(&scene(&rs), "c1", "mermaid-timeline").unwrap();
        assert!(out.ends_with("    section 你\n        2026-12-13 : 0.16 定方向 : a：b\n"), "{out}");
    }

    #[test]
    fn markdown_and_csv() {
        let md = run(&scene(&records()), "c2", "markdown").unwrap();
        let lines: Vec<&str> = md.lines().collect();
        assert_eq!(lines[0], "| 横轴栏 | 标题 | 副标题 | 角标 | 时间 |");
        assert_eq!(lines[1], "| --- | --- | --- | --- | --- |");
        assert_eq!(lines.len(), 4, "{md}");
        assert_eq!(lines[2], "| 待办 | rapp gather 的 4 条命令 | Windows 上的 Host |  | 2026-12-13 11:08 |");
        assert_eq!(lines[3], "| 进行中 | 中心服务加 gather | Mac 上的 Host | High | 2026-12-13 12:06 |");

        let mut rs = records();
        rs.push(rec(json!({"v": 1, "id": "p-1797163700-01", "at": 1_797_163_700u64, "scope": "rapp", "layer": "project",
                           "kind": "item", "src": "issues", "title": "a|b, c", "key": "item:pipe", "state": "todo"})));
        let c = scene(&rs);
        let md = run(&c, "c2", "markdown").unwrap();
        assert!(md.contains("| 待办 | a\\|b, c |  |  | "), "{md}");
        assert_eq!(md.lines().count(), 5);

        let csv = run(&c, "c2", "csv").unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "x,y,title,sub,badge,value,unit,at,until,record,key");
        assert_eq!(lines.len(), 4, "{csv}");
        assert_eq!(lines[1], "待办,,rapp gather 的 4 条命令,Windows 上的 Host,,,,2026-12-13T11:08:20Z,,250068177-1797160100-01,item:RAPP-261213-02");
        assert_eq!(lines[2], "待办,,\"a|b, c\",,,,,2026-12-13T12:08:20Z,,p-1797163700-01,item:pipe");
        assert!(lines[3].contains(",2026-12-13T12:06:40Z,"), "{}", lines[3]);
    }

    #[test]
    fn csv_quotes_and_lines() {
        let mut rs = records();
        rs.push(rec(json!({"v": 1, "id": "q-1797163700-01", "at": 1_797_163_700u64, "scope": "rapp", "layer": "project",
                           "kind": "item", "src": "issues", "title": "说 \"好\"\n第二行", "key": "item:q", "state": "done"})));
        let c = scene(&rs);
        let csv = run(&c, "c2", "csv").unwrap();
        assert!(csv.contains("完成,,\"说 \"\"好\"\"\n第二行\","), "{csv}");
        let md = run(&c, "c2", "markdown").unwrap();
        assert!(md.contains("| 完成 | 说 \"好\" 第二行 |"), "{md}");
        assert_eq!(run(&c, "c2", "mermaid-kanban").unwrap().lines().last(), Some("    card3[说 \"好\" 第二行]"));
    }

    #[test]
    fn refusals() {
        let c = scene_with(
            &records(),
            vec![
                json!({"id": "c3", "type": "group", "x": 0, "y": 800, "width": 960, "height": 320,
                       "rapp": {"v": 1, "role": "frame", "template": "mermaid", "source": {"file": "docs/flow.mmd"}}}),
                json!({"id": "c4", "type": "group", "x": 0, "y": 1200, "width": 960, "height": 320,
                       "rapp": {"v": 1, "role": "frame", "template": "nope", "source": {"gather": {}}}}),
            ],
        );
        assert_eq!(run(&c, "c2", "mermaid-timeline"), Err("时间线只能从按时间排的容器导出".into()));
        assert_eq!(run(&c, "c1", "mermaid-kanban"), Err("看板只能从按栏分的容器导出".into()));
        assert_eq!(Format::parse("mermaid-quadrant"), Err("这种格式第 2 段还不能导出".into()));
        assert_eq!(Format::parse("vega-lite"), Err("这种格式第 2 段还不能导出".into()));
        assert_eq!(run(&c, "c9", "csv"), Err("没有叫 c9 的容器".into()));
        assert_eq!(run(&c, "t1", "csv"), Err("没有叫 t1 的容器".into()));
        for id in ["c3", "c4"] {
            assert_eq!(run(&c, id, "markdown"), Err("这个容器没有卡片可导出".into()), "{id}");
        }
        for f in [Format::MermaidKanban, Format::MermaidTimeline, Format::Markdown, Format::Csv] {
            assert_eq!(Format::parse(f.word()), Ok(f));
        }
    }

    #[test]
    fn overfull_cell_keeps_its_rows() {
        let risk = |id: &str, prob: u64, impact: u64| {
            rec(json!({"v": 1, "id": id, "at": NOW - 100, "scope": "rapp", "layer": "project", "kind": "risk",
                       "title": id, "key": format!("risk:{id}"), "state": "open", "fields": {"prob": prob, "impact": impact}}))
        };
        let rs = vec![risk("a", 1, 5), risk("b", 1, 5), risk("c", 1, 5), risk("d", 2, 3)];
        let frame = json!({"id": "r1", "type": "group", "x": 0, "y": 800, "width": 960, "height": 320, "label": "风险",
                           "rapp": {"v": 1, "role": "frame", "template": "risk", "source": {"gather": {}}}});
        let c = scene_with(&rs, vec![frame]);
        // The cell (1, 5) is too short for three cards: the later ones run into the rows below.
        let ys: Vec<i64> = ["a", "b", "c"].iter().map(|k| c.node(&format!("r1/k/risk:{k}")).unwrap().y).collect();
        assert!(ys[2] >= c.node("r1/y/3").unwrap().y, "{ys:?}");
        assert_eq!(c.node("r1/k/risk:c").unwrap().ext().unwrap()["data"]["lane"], json!({"x": 1, "y": 5}));

        let csv = run(&c, "r1", "csv").unwrap();
        let rows: Vec<(&str, &str, &str)> = csv
            .lines()
            .skip(1)
            .map(|l| {
                let f: Vec<&str> = l.split(',').collect();
                (f[0], f[1], f[2])
            })
            .collect();
        assert_eq!(rows, [("1", "5", "a"), ("1", "5", "b"), ("1", "5", "c"), ("2", "3", "d")], "{csv}");
        let md = run(&c, "r1", "markdown").unwrap();
        let rows: Vec<&str> = md.lines().skip(2).collect();
        assert!(rows[..3].iter().all(|r| r.starts_with("| 1 | 5 | ")), "{md}");
        assert!(rows[3].starts_with("| 2 | 3 | d |"), "{md}");
    }

    #[test]
    fn markdown_escapes_backslashes() {
        let mut rs = records();
        rs.push(rec(json!({"v": 1, "id": "s-1797163700-01", "at": 1_797_163_700u64, "scope": "rapp", "layer": "project",
                           "kind": "item", "src": "issues", "title": "a\\", "key": "item:slash", "state": "todo"})));
        let md = run(&scene(&rs), "c2", "markdown").unwrap();
        assert!(md.contains("| 待办 | a\\\\ |  |  | "), "{md}");
    }
}
