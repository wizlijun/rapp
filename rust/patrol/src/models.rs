//! MODELS.md: the Host's model policy (model tier spec 2026-12-12 §5): the models this Host may use, each with its
//! tier, and the Host's own rules of which work takes which tier (the section [`USES`]). Where there is none, rApp
//! writes a draft from the default table (`gui/assets/model_tiers.json`). It counts once the owner confirms it in Host
//! settings: that records the tag of its rows in `.rapp-host/models-confirmed` ([`CONFIRMED`]; not in `rapp-host.json`,
//! which an older rapp would then refuse to read), so any later change of the rows takes the confirmation back. The rules
//! under [`USES`] are the Host's own and do not.
//!
//! The model table is the first Markdown table outside code blocks and outside [`USES`]; any other table is the Host's
//! own text, read as nothing and kept as it is.

use crate::config::FILE as CONFIG;
use crate::profile::tag;
use crate::store::{move_new, write_atomic, Store};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub const FILE: &str = "MODELS.md";
/// In `.rapp-host/`: the tag of the rows the owner confirmed.
pub const CONFIRMED: &str = "models-confirmed";
/// The heading of the Host's rules.
pub const USES: &str = "哪类活用哪一档";
/// In `.rapp-host/`: the tag of the draft as rApp wrote it.
const DRAFT: &str = "models-draft";
/// The tiers, from the top: id and the word in the file.
pub const TIERS: [(&str, &str); 4] = [("top", "顶级"), ("strong", "强"), ("mid", "中"), ("light", "轻")];
const LOCK_WAIT: Duration = Duration::from_secs(3);
const HEAD: &str = "# 模型策略\n\n<!-- rApp 读下面这张表：这台机器上的 Host 能用哪些模型、各在哪一档。表改了，要东家在 Host 设置里确认才生效。 -->\n";
const USES_DRAFT: &str = "- 设计、审查、排查难题：顶级\n- 写代码：强\n- 查资料、汇总：中\n- 批量改名、格式整理：轻";
const TABLE_HEAD: &str = "| 厂家 | 型号 | 深度 | 档 |\n|---|---|---|---|";
const VENDOR_MAX: usize = 40;
const MODEL_MAX: usize = 80;
const USES_MAX: usize = 4000;
/// What a Host uses before the owner confirms: each vendor's default.
pub const FALLBACK: &str = "各家默认的强档 · H";

/// A vendor of the default table: its id, its name, and the model and depth of each tier in [`TIERS`] order.
struct Vendor {
    id: String,
    name: String,
    tiers: Vec<(String, String)>,
}

fn table() -> &'static [Vendor] {
    static T: OnceLock<Vec<Vendor>> = OnceLock::new();
    T.get_or_init(|| {
        let v: Value = serde_json::from_str(include_str!("../../../gui/assets/model_tiers.json")).unwrap_or_default();
        let vendor = |x: &Value| {
            let tier = |t: &str| Some((x["tiers"][t][0].as_str()?.to_string(), x["tiers"][t][1].as_str()?.to_string()));
            let tiers = TIERS.iter().map(|(t, _)| tier(t)).collect::<Option<Vec<_>>>()?;
            Some(Vendor { id: x["id"].as_str()?.into(), name: x["name"].as_str()?.into(), tiers })
        };
        v["vendors"].as_array().into_iter().flatten().filter_map(vendor).collect()
    })
}

/// One model the Host may use: vendor id (the table's, else as written in lower case), model id in lower case, depth
/// (0, L, M, H, XH, MX) and tier id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub vendor: String,
    pub model: String,
    pub effort: String,
    pub tier: String,
}

fn clean(s: &str) -> &str {
    s.trim().trim_matches('`').trim()
}

fn vendor_of(s: &str) -> Result<String, String> {
    let s = clean(s);
    if s.is_empty() {
        return Err("厂家没写".into());
    }
    if let Some(v) = table().iter().find(|v| v.id.eq_ignore_ascii_case(s) || v.name.eq_ignore_ascii_case(s)) {
        return Ok(v.id.clone());
    }
    if s.chars().count() > VENDOR_MAX || s.chars().any(char::is_control) {
        return Err(format!("厂家最多 {VENDOR_MAX} 个字"));
    }
    Ok(s.to_lowercase())
}

fn model_of(s: &str) -> Result<String, String> {
    let m = clean(s).to_lowercase();
    let ok = !m.is_empty() && m.len() <= MODEL_MAX && m.chars().all(|c| c.is_ascii_alphanumeric() || "._:/-".contains(c));
    if ok {
        Ok(m)
    } else {
        Err("型号要写成 claude-opus-5-5 这样：字母、数字和 . - _ : /".into())
    }
}

fn effort_of(s: &str) -> Result<String, String> {
    let e = match clean(s).to_lowercase().as_str() {
        "0" | "none" | "minimal" | "off" => "0",
        "l" | "low" => "L",
        "m" | "medium" => "M",
        "h" | "high" => "H",
        "xh" | "xhigh" => "XH",
        "mx" | "max" => "MX",
        _ => return Err("深度只能是 0、L、M、H、XH、MX".into()),
    };
    Ok(e.into())
}

fn tier_of(s: &str) -> Result<String, String> {
    let t = clean(s);
    let t = t.strip_suffix('档').unwrap_or(t).trim();
    TIERS.iter().find(|(id, zh)| id.eq_ignore_ascii_case(t) || *zh == t).map(|(id, _)| id.to_string()).ok_or("档只能是 顶级、强、中、轻".into())
}

fn tier_word(id: &str) -> &str {
    TIERS.iter().find(|(t, _)| *t == id).map_or(id, |(_, zh)| zh)
}

impl Row {
    fn of_cells(vendor: &str, model: &str, effort: &str, tier: &str) -> Result<Row, String> {
        Ok(Row { vendor: vendor_of(vendor)?, model: model_of(model)?, effort: effort_of(effort)?, tier: tier_of(tier)? })
    }

    /// One sent as `{vendor, model, effort, tier}`, read as leniently as a line of the table.
    pub fn of_json(v: &Value) -> Result<Row, String> {
        let s = |k: &str| v[k].as_str().ok_or(format!("{k} 要是文字"));
        Row::of_cells(s("vendor")?, s("model")?, s("effort")?, s("tier")?)
    }

    pub fn json(&self) -> Value {
        json!({"vendor": self.vendor, "model": self.model, "effort": self.effort, "tier": self.tier})
    }

    /// Vendor, model and depth: what may be in the table once.
    fn which(&self) -> String {
        format!("{}|{}|{}", self.vendor, self.model, self.effort)
    }

    fn line(&self) -> String {
        let vendor = table().iter().find(|v| v.id == self.vendor).map_or(self.vendor.as_str(), |v| v.name.as_str());
        format!("| {vendor} | {} | {} | {} |", self.model, self.effort, tier_word(&self.tier))
    }
}

/// A line of the table that was not read, 1-based, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Bad {
    pub line: usize,
    pub text: String,
    pub why: String,
}

/// MODELS.md read: the rows, the rules as written (none without the section), and the lines not read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Policy {
    pub rows: Vec<Row>,
    pub uses: Option<String>,
    pub errors: Vec<Bad>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    /// A line of the model table: the first table outside the rules and code blocks.
    Table,
    UsesHead,
    /// Under the rules' heading.
    Uses,
}

/// A Markdown heading's level and title.
fn heading(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    let n = t.chars().take_while(|c| *c == '#').count();
    let rest = &t[n..];
    (1..=6).contains(&n).then_some(())?;
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some((n, rest.trim()))
}

fn kinds(lines: &[&str]) -> Vec<Kind> {
    let mut out = Vec::with_capacity(lines.len());
    let (mut fence, mut uses) = (false, None);
    // Whether the model table has begun, and whether it is over: any line not of it ends it.
    let (mut began, mut over) = (false, false);
    for l in lines {
        let t = l.trim_start();
        let k = if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            if uses.is_some() { Kind::Uses } else { Kind::Text }
        } else if fence {
            if uses.is_some() { Kind::Uses } else { Kind::Text }
        } else if let Some((n, title)) = heading(l) {
            if uses.is_some_and(|level| n > level) {
                Kind::Uses
            } else if title.trim_end_matches([':', '：']).trim() == USES {
                uses = Some(n);
                Kind::UsesHead
            } else {
                uses = None;
                Kind::Text
            }
        } else if uses.is_some() {
            Kind::Uses
        } else if t.starts_with('|') && !over {
            began = true;
            Kind::Table
        } else {
            Kind::Text
        };
        if began && k != Kind::Table {
            over = true;
        }
        out.push(k);
    }
    out
}

fn cells(line: &str) -> Vec<&str> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    t.split('|').map(str::trim).collect()
}

/// The table's heading row, or the line under it.
fn not_a_row(cells: &[&str]) -> bool {
    let first = cells.first().map_or("", |c| clean(c));
    first == "厂家" || first.eq_ignore_ascii_case("vendor") || cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'))
}

pub fn parse(text: &str) -> Policy {
    let lines: Vec<&str> = text.lines().collect();
    let kinds = kinds(&lines);
    let mut p = Policy::default();
    let mut seen: Vec<(String, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate().filter(|(i, _)| kinds[*i] == Kind::Table) {
        let cells = cells(l);
        if not_a_row(&cells) {
            continue;
        }
        let n = i + 1;
        let row = match cells[..] {
            [v, m, e, t] => Row::of_cells(v, m, e, t),
            _ => Err("要有 4 格：厂家、型号、深度、档".into()),
        };
        let row = row.and_then(|r| match seen.iter().find(|(w, _)| *w == r.which()) {
            Some((_, at)) => Err(format!("和第 {at} 行重了")),
            None => Ok(r),
        });
        match row {
            Ok(r) => {
                seen.push((r.which(), n));
                p.rows.push(r);
            }
            Err(why) => p.errors.push(Bad { line: n, text: l.trim().to_string(), why }),
        }
    }
    if let Some(h) = kinds.iter().position(|k| *k == Kind::UsesHead) {
        let body: Vec<&str> = lines[h + 1..].iter().zip(&kinds[h + 1..]).take_while(|(_, k)| **k == Kind::Uses).map(|(l, _)| *l).collect();
        p.uses = Some(body.join("\n").trim().to_string());
    }
    p
}

/// The tag of `rows` as they mean: neither their order nor how they were spelled counts.
pub fn rows_tag(rows: &[Row]) -> String {
    let mut k: Vec<String> = rows.iter().map(|r| format!("{}|{}", r.which(), r.tier)).collect();
    k.sort();
    tag(k.join("\n").as_bytes())
}

fn table_text(rows: &[Row]) -> String {
    let mut t = TABLE_HEAD.to_string();
    for r in rows {
        t.push('\n');
        t.push_str(&r.line());
    }
    t
}

/// The default table's four tiers of each vendor.
pub fn draft_rows() -> Vec<Row> {
    let row = |v: &Vendor, (i, (t, _)): (usize, &(&str, &str))| Row {
        vendor: v.id.clone(),
        model: v.tiers[i].0.clone(),
        effort: v.tiers[i].1.clone(),
        tier: t.to_string(),
    };
    table().iter().flat_map(|v| TIERS.iter().enumerate().map(move |t| row(v, t))).collect()
}

/// The draft rApp writes where there is no MODELS.md.
pub fn draft() -> String {
    format!("{HEAD}\n{}\n\n## {USES}\n\n{USES_DRAFT}\n", table_text(&draft_rows()))
}

/// `text` with its table made `rows` and/or its rules `uses`; every other line kept. A part not there is added: the
/// table before the rules, the rules at the end.
pub fn replace(text: &str, rows: Option<&[Row]>, uses: Option<&str>) -> String {
    let base = if text.trim().is_empty() { HEAD } else { text };
    let lines: Vec<&str> = base.lines().collect();
    let kinds = kinds(&lines);
    let mut out: Vec<String> = Vec::new();
    let mut table_done = rows.is_none();
    let mut i = 0;
    while i < lines.len() {
        match (kinds[i], rows) {
            (Kind::Table, Some(rows)) => {
                while i < lines.len() && kinds[i] == Kind::Table {
                    i += 1;
                }
                if !table_done {
                    out.push(table_text(rows));
                    table_done = true;
                }
            }
            (Kind::UsesHead, _) => {
                if let (false, Some(rows)) = (table_done, rows) {
                    out.extend([table_text(rows), String::new()]);
                    table_done = true;
                }
                out.push(lines[i].to_string());
                i += 1;
                if let Some(u) = uses {
                    while i < lines.len() && kinds[i] == Kind::Uses {
                        i += 1;
                    }
                    out.push(String::new());
                    if !u.trim().is_empty() {
                        out.push(u.trim().to_string());
                    }
                    if i < lines.len() {
                        out.push(String::new());
                    }
                }
            }
            _ => {
                out.push(lines[i].to_string());
                i += 1;
            }
        }
    }
    let trim = |out: &mut Vec<String>| {
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
    };
    if let (false, Some(rows)) = (table_done, rows) {
        trim(&mut out);
        out.extend([String::new(), table_text(rows)]);
    }
    if let (Some(u), false) = (uses, kinds.contains(&Kind::UsesHead)) {
        trim(&mut out);
        out.extend([String::new(), format!("## {USES}"), String::new(), u.trim().to_string()]);
    }
    trim(&mut out);
    out.join("\n") + "\n"
}

/// MODELS.md as it is: its revision (of no content when there is none), whether it is there, what it says, whether the
/// owner confirmed its rows, and whether it is still the draft as rApp wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub rev: String,
    pub exists: bool,
    pub policy: Policy,
    pub confirmed: bool,
    pub draft: bool,
}

/// The tag of the rows the owner confirmed.
fn confirmed_tag(dir: &Path) -> Option<String> {
    std::fs::read_to_string(Store::of(dir).root.join(CONFIRMED)).ok().map(|t| t.trim().to_string())
}

fn read_text(dir: &Path) -> Result<Option<String>, String> {
    match std::fs::read(dir.join(FILE)) {
        Ok(b) => String::from_utf8(b).map(Some).map_err(|_| format!("{FILE} 不是 UTF-8 文字")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{FILE} 读不了：{e}")),
    }
}

fn view(dir: &Path, text: Option<&str>) -> View {
    let t = text.unwrap_or("");
    let policy = parse(t);
    let rev = tag(t.as_bytes());
    let confirmed = !policy.rows.is_empty() && confirmed_tag(dir).is_some_and(|c| c == rows_tag(&policy.rows));
    let draft = text.is_some() && std::fs::read_to_string(Store::of(dir).root.join(DRAFT)).is_ok_and(|d| d.trim() == rev);
    View { rev, exists: text.is_some(), policy, confirmed, draft }
}

pub fn read(dir: &Path) -> Result<View, String> {
    Ok(view(dir, read_text(dir)?.as_deref()))
}

/// `{file, rev, rows, uses, confirmed, draft, errors}` (`host_get`, `host_set`).
pub fn json(v: &View) -> Value {
    let rows: Vec<Value> = v.policy.rows.iter().map(Row::json).collect();
    let errors: Vec<Value> = v.policy.errors.iter().map(|e| json!({"line": e.line, "text": e.text, "why": e.why})).collect();
    json!({"file": FILE, "rev": v.rev, "rows": rows, "uses": v.policy.uses, "confirmed": v.confirmed, "draft": v.draft, "errors": errors})
}

/// The rows the owner confirmed, while MODELS.md still has them; none otherwise.
pub fn confirmed_rows(dir: &Path) -> Option<Vec<Row>> {
    read(dir).ok().filter(|v| v.confirmed).map(|v| v.policy.rows)
}

/// Writes the draft where `dir` (which must be there) has no MODELS.md; never over one. The file written, if any.
pub fn ensure_draft(dir: &Path) -> Result<Option<PathBuf>, String> {
    let path = dir.join(FILE);
    if std::fs::symlink_metadata(&path).is_ok() {
        return Ok(None);
    }
    if !dir.is_dir() {
        return Err("Host 目录还不在".into());
    }
    let text = draft();
    write_atomic(&Store::of(dir).root.join(DRAFT), tag(text.as_bytes()).as_bytes())?;
    let tmp = dir.join(format!(".{FILE}.{}.draft", std::process::id()));
    write_atomic(&tmp, text.as_bytes())?;
    match move_new(&tmp, &path) {
        Ok(()) => Ok(Some(path)),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            // Written by someone else meanwhile: theirs stays.
            if std::fs::symlink_metadata(&path).is_ok() {
                Ok(None)
            } else {
                Err(e)
            }
        }
    }
}

/// What `host_set` changes: the rows, the rules, and whether the owner confirms the rows (as they are after the change).
/// Rows are not written over lines of the table that were not read unless `drop_unreadable` says so (「删掉读不懂的行」):
/// they would go unseen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Change {
    pub rows: Option<Vec<Row>>,
    pub uses: Option<String>,
    pub confirm: bool,
    pub drop_unreadable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Write {
    /// Written (or nothing to change); MODELS.md now.
    Done(View),
    /// MODELS.md changed since the revision given: nothing written; as it is now.
    Stale(View),
}

/// Changes MODELS.md of `dir`, which the caller read at `rev`; a confirmation records the tag of the rows written.
pub fn set(dir: &Path, rev: &str, c: &Change) -> Result<Write, String> {
    if c.rows.is_none() && c.uses.is_none() && !c.confirm {
        return Err("没有要改的".into());
    }
    if c.confirm && !dir.join(CONFIG).is_file() {
        return Err(crate::config::NO_CONFIG.into());
    }
    if c.uses.as_ref().is_some_and(|u| u.chars().count() > USES_MAX) {
        return Err(format!("「{USES}」最多 {USES_MAX} 个字"));
    }
    if let Some(rows) = &c.rows {
        for (i, r) in rows.iter().enumerate() {
            if rows[..i].iter().any(|o| o.which() == r.which()) {
                return Err(format!("{} {} 写重了", r.model, r.effort));
            }
        }
    }
    let text = {
        let _lock = Store::of(dir).lock_wait(LOCK_WAIT)?;
        let was = read_text(dir)?;
        let now = was.as_deref().unwrap_or("");
        if tag(now.as_bytes()) != rev {
            return Ok(Write::Stale(view(dir, was.as_deref())));
        }
        let unread = parse(now).errors.len();
        if c.rows.is_some() && unread > 0 && !c.drop_unreadable {
            return Err(format!("表里有 {unread} 行读不懂，没改。先改好那几行，或者点「删掉读不懂的行」"));
        }
        let new = match (&c.rows, &c.uses) {
            (None, None) => now.to_string(),
            (rows, uses) => replace(now, rows.as_deref(), uses.as_deref()),
        };
        let p = parse(&new);
        if c.confirm && p.rows.is_empty() {
            return Err("表里一个模型也没有，没法确认".into());
        }
        if c.confirm && !p.errors.is_empty() {
            return Err(format!("表里有 {} 行读不懂，先改好再确认", p.errors.len()));
        }
        if was.as_deref() != Some(new.as_str()) {
            let target = crate::soul::target_of(dir, FILE)?;
            let perms = std::fs::metadata(&target).ok().map(|m| m.permissions());
            write_atomic(&target, new.as_bytes())?;
            if let Some(p) = perms {
                let _ = std::fs::set_permissions(&target, p);
            }
        }
        if c.confirm {
            write_atomic(&Store::of(dir).root.join(CONFIRMED), rows_tag(&p.rows).as_bytes())?;
        }
        new
    };
    Ok(Write::Done(view(dir, Some(&text))))
}

/// `rapp host status`'s line on the policy, and its JSON `{exists, confirmed, draft, rows, errors}`.
pub fn status(dir: &Path) -> (String, Value) {
    let v = match read(dir) {
        Ok(v) => v,
        Err(e) => return (format!("模型策略：{e}"), json!({"error": e})),
    };
    let n = v.policy.rows.len();
    let mut line = match (v.exists, v.confirmed, v.draft) {
        (false, ..) => format!("模型策略：还没有 {FILE}；派小弟先用{FALLBACK}"),
        (_, true, _) => format!("模型策略：{FILE} 东家确认过，{n} 个模型"),
        (_, false, true) => format!("模型策略：{FILE} 是按默认表起的草稿，东家还没确认。核对、改好后，让东家在「Host 设置 › 模型」里确认；确认前派小弟用{FALLBACK}"),
        (_, false, false) => format!("模型策略：{FILE} 东家还没确认，让东家在「Host 设置 › 模型」里确认；确认前派小弟用{FALLBACK}"),
    };
    if !v.policy.errors.is_empty() {
        let at: Vec<String> = v.policy.errors.iter().map(|e| e.line.to_string()).collect();
        line += &format!("；第 {} 行读不懂，不算数", at.join("、"));
    }
    let errors = json(&v)["errors"].take();
    (line, json!({"exists": v.exists, "confirmed": v.confirmed, "draft": v.draft, "rows": n, "errors": errors}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(v: &str, m: &str, e: &str, t: &str) -> Row {
        Row { vendor: v.into(), model: m.into(), effort: e.into(), tier: t.into() }
    }

    /// A Host's directory with a `rapp-host.json`.
    fn host() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(CONFIG), "{\n  \"version\": 1\n}\n").unwrap();
        t
    }

    #[test]
    fn the_default_table_has_four_tiers_a_vendor() {
        let rows = draft_rows();
        assert_eq!(rows.len(), 16);
        assert_eq!(rows[1], row("anthropic", "claude-opus-5-5", "H", "strong"));
        assert_eq!(rows[4], row("openai", "gpt-6.2-astra", "H", "top"));
        assert_eq!(rows[12], row("deepseek", "deepseek-v4-pro", "MX", "top"));
        assert_eq!(rows[15], row("deepseek", "deepseek-v4.1-flash", "L", "light"));
    }

    #[test]
    fn the_draft_reads_back_as_written() {
        let text = draft();
        assert!(text.starts_with("# 模型策略\n\n<!-- rApp 读下面这张表"), "{text}");
        assert!(text.contains("| Anthropic | claude-opus-5-5 | H | 强 |\n"), "{text}");
        let p = parse(&text);
        assert_eq!((p.rows, p.errors), (draft_rows(), vec![]));
        assert_eq!(p.uses.as_deref(), Some("- 设计、审查、排查难题：顶级\n- 写代码：强\n- 查资料、汇总：中\n- 批量改名、格式整理：轻"));
    }

    #[test]
    fn parse_is_lenient() {
        let text = "# 模型策略\n\n|厂家|型号|深度|档|\n| :-- | --- | --- | --- |\n|  anthropic | `Claude-Opus-5-5` | high | 强档 |\n| google | gemini-4-neon | XH | 顶级 |\n| Moonshot | kimi-k3 | 0 | light |\nOpenAI | gpt-6.2-sol | m | Mid\n| x | y | H | 什么 |\n";
        let p = parse(text);
        assert_eq!(p.errors, vec![], "{p:?}");
        assert_eq!(
            p.rows,
            vec![row("anthropic", "claude-opus-5-5", "H", "strong"), row("google", "gemini-4-neon", "XH", "top"), row("moonshot", "kimi-k3", "0", "light")]
        );
        // A line that does not start with a bar ends the table: what follows is another one, not read.
        assert_eq!(p.uses, None);
    }

    #[test]
    fn bad_rows_are_said_with_their_line() {
        let text = "# 模型策略\n\n| 厂家 | 型号 | 深度 | 档 |\n|---|---|---|---|\n| Anthropic | claude-opus-5-5 | H | 强 |\n| Anthropic | claude opus | H | 强 |\n| OpenAI | gpt-6.2-sol | huge | 强 |\n| OpenAI | gpt-6.2-sol | H | 超强 |\n| OpenAI | gpt-6.2-sol |\n| anthropic | claude-opus-5-5 | high | 中 |\n|  | x | H | 强 |\n";
        let p = parse(text);
        assert_eq!(p.rows, vec![row("anthropic", "claude-opus-5-5", "H", "strong")]);
        let lines: Vec<usize> = p.errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, vec![6, 7, 8, 9, 10, 11], "{:?}", p.errors);
        assert!(p.errors[0].why.contains("型号"), "{:?}", p.errors[0]);
        assert!(p.errors[1].why.contains("深度"), "{:?}", p.errors[1]);
        assert!(p.errors[2].why.contains("档"), "{:?}", p.errors[2]);
        assert!(p.errors[3].why.contains("4 格"), "{:?}", p.errors[3]);
        assert!(p.errors[4].why.contains("第 5 行"), "{:?}", p.errors[4]);
        assert!(p.errors[5].why.contains("厂家"), "{:?}", p.errors[5]);
        assert_eq!(p.errors[2].text, "| OpenAI | gpt-6.2-sol | H | 超强 |");
    }

    #[test]
    fn the_uses_section_as_it_is() {
        let text = "# 模型策略\n\n| a | b | H | 强 |\n\n### 哪类活用哪一档：\n\n写代码：强\n\n| 活 | 档 |\n|---|---|\n| 审查 | 顶级 |\n\n#### 细则\n\n- 小改动：中\n\n## 别的\n\n| openai | gpt-6.2-sol | M | 中 |\n";
        let p = parse(text);
        assert_eq!(p.uses.as_deref(), Some("写代码：强\n\n| 活 | 档 |\n|---|---|\n| 审查 | 顶级 |\n\n#### 细则\n\n- 小改动：中"));
        // The rules' own table is not part of the policy, nor is any table after the first.
        assert_eq!(p.rows, vec![row("a", "b", "H", "strong")]);
        assert_eq!(p.errors, vec![]);
        // The first may come after the rules.
        let after = "## 哪类活用哪一档\n\n| 活 | 档 |\n|---|---|\n\n## 表\n\n| openai | gpt-6.2-sol | M | 中 |\n\n| 别的 | 表 |\n";
        assert_eq!((parse(after).rows, parse(after).errors), (vec![row("openai", "gpt-6.2-sol", "M", "mid")], vec![]));
        // A table in a code block is an example, not a row.
        let fenced = "```\n| x | y | H | 强 |\n```\n";
        assert_eq!(parse(fenced), Policy::default());
    }

    #[test]
    fn rows_tag_ignores_order_and_spelling() {
        let a = parse("| Anthropic | claude-opus-5-5 | H | 强 |\n| OpenAI | gpt-6.2-sol | M | 中 |\n").rows;
        let b = parse("| openai | GPT-6.2-SOL | medium | mid |\n| anthropic | claude-opus-5-5 | high | strong |\n").rows;
        assert_eq!(rows_tag(&a), rows_tag(&b));
        let c = parse("| Anthropic | claude-opus-5-5 | H | 顶级 |\n| OpenAI | gpt-6.2-sol | M | 中 |\n").rows;
        assert_ne!(rows_tag(&a), rows_tag(&c));
    }

    #[test]
    fn replace_keeps_the_rest() {
        let text = "# 模型策略\n\n说明一句。\n\n| 厂家 | 型号 | 深度 | 档 |\n|---|---|---|---|\n| Anthropic | claude-opus-5-5 | H | 强 |\n\n## 哪类活用哪一档\n\n- 写代码：强\n\n## 备注\n\n别动这里。\n";
        let rows = vec![row("anthropic", "claude-sonnet-5-5", "H", "mid")];
        let new = replace(text, Some(&rows), None);
        assert_eq!(new, "# 模型策略\n\n说明一句。\n\n| 厂家 | 型号 | 深度 | 档 |\n|---|---|---|---|\n| Anthropic | claude-sonnet-5-5 | H | 中 |\n\n## 哪类活用哪一档\n\n- 写代码：强\n\n## 备注\n\n别动这里。\n");
        let new = replace(text, None, Some("- 都用强"));
        assert_eq!(parse(&new).uses.as_deref(), Some("- 都用强"));
        assert!(new.ends_with("## 哪类活用哪一档\n\n- 都用强\n\n## 备注\n\n别动这里。\n"), "{new}");
        assert_eq!(parse(&new).rows, parse(text).rows);
        // Neither there: both added.
        let new = replace("# 我的\n", Some(&rows), Some("- 都用中"));
        let p = parse(&new);
        assert_eq!((p.rows, p.uses.as_deref()), (rows.clone(), Some("- 都用中")));
        assert!(new.starts_with("# 我的\n"));
        // Nothing at all: the heading first.
        assert!(replace("", Some(&rows), None).starts_with("# 模型策略\n"));
        // Only the first table is the model table: every other one stays as it is, bad lines and all.
        let more = "# 模型策略\n\n| Anthropic | claude-opus-5-5 | H | 强 |\n| x | y | H | 什么 |\n\n## 费用\n\n| 型号 | 每月 |\n|---|---|\n| claude-opus-5-5 | 200 |\n\n| 厂家 | 型号 | 深度 | 档 |\n| OpenAI | gpt-6.2-sol | M | 中 |\n\n## 哪类活用哪一档\n\n| 活 | 档 |\n|---|---|\n| 审查 | 顶级 |\n";
        let p = parse(more);
        assert_eq!((p.rows.len(), p.errors.len()), (1, 1), "{p:?}");
        let new = replace(more, Some(&rows), None);
        assert_eq!(new, more.replace("| Anthropic | claude-opus-5-5 | H | 强 |\n| x | y | H | 什么 |\n", &format!("{}\n", table_text(&rows))));
        assert_eq!(parse(&new).rows, rows);
        assert_eq!(replace(&new, None, Some("- 都用中")), new.replace("| 活 | 档 |\n|---|---|\n| 审查 | 顶级 |\n", "- 都用中\n"));
    }

    #[test]
    fn the_draft_is_written_once() {
        let t = host();
        let written = ensure_draft(t.path()).unwrap();
        assert_eq!(written, Some(t.path().join(FILE)));
        let v = read(t.path()).unwrap();
        assert!(v.draft && !v.confirmed, "{v:?}");
        assert_eq!(v.policy.rows.len(), 16);
        // Changed by the Host: kept, and no longer the draft.
        std::fs::write(t.path().join(FILE), "# 模型策略\n\n| Anthropic | claude-opus-5-5 | H | 强 |\n").unwrap();
        assert_eq!(ensure_draft(t.path()).unwrap(), None);
        let v = read(t.path()).unwrap();
        assert!(!v.draft);
        assert_eq!(v.policy.rows.len(), 1);
        // No directory: nothing written.
        assert!(ensure_draft(&t.path().join("gone")).is_err());
        assert!(!t.path().join("gone").exists());
    }

    #[test]
    fn json_shape() {
        let t = host();
        ensure_draft(t.path()).unwrap();
        let v = json(&read(t.path()).unwrap());
        assert_eq!(v["file"], "MODELS.md");
        assert_eq!(v["rev"], tag(draft().as_bytes()));
        assert_eq!(v["rows"][1], serde_json::json!({"vendor": "anthropic", "model": "claude-opus-5-5", "effort": "H", "tier": "strong"}));
        assert_eq!((&v["confirmed"], &v["draft"], &v["errors"]), (&serde_json::json!(false), &serde_json::json!(true), &serde_json::json!([])));
        assert!(v["uses"].as_str().unwrap().starts_with("- 设计"));
        std::fs::write(t.path().join(FILE), "| x | y | H | 什么 |\n").unwrap();
        let v = json(&read(t.path()).unwrap());
        assert_eq!(v["errors"][0]["line"], 1);
        assert_eq!(v["uses"], Value::Null);
    }

    #[test]
    fn set_at_rev_stale_and_confirm() {
        let t = host();
        ensure_draft(t.path()).unwrap();
        let rev = read(t.path()).unwrap().rev;
        // A bare confirm takes the file as it is.
        let done = set(t.path(), &rev, &Change { confirm: true, ..Change::default() }).unwrap();
        let Write::Done(v) = done else { panic!("{done:?}") };
        assert!(v.confirmed && v.draft, "{v:?}");
        assert_eq!(confirmed_rows(t.path()), Some(draft_rows()));
        // Beside the draft's tag, not in rapp-host.json: an older rapp refuses a field it does not know.
        let confirmed = std::fs::read_to_string(t.path().join(".rapp-host").join(CONFIRMED)).unwrap();
        assert_eq!(confirmed, rows_tag(&draft_rows()));
        assert_eq!(std::fs::read_to_string(t.path().join(CONFIG)).unwrap(), "{\n  \"version\": 1\n}\n");
        crate::Config::load(t.path()).unwrap();
        // An old revision: nothing written.
        let rows = vec![row("anthropic", "claude-opus-5-5", "H", "strong")];
        let stale = set(t.path(), "old", &Change { rows: Some(rows.clone()), confirm: true, ..Change::default() }).unwrap();
        assert!(matches!(&stale, Write::Stale(s) if s.rev == rev), "{stale:?}");
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), draft());
        // The owner's change comes with its confirmation.
        let Write::Done(v) = set(t.path(), &rev, &Change { rows: Some(rows.clone()), uses: Some("- 都用强".into()), confirm: true, ..Change::default() }).unwrap() else { panic!() };
        assert!(v.confirmed && !v.draft);
        assert_eq!((v.policy.rows.clone(), v.policy.uses.as_deref()), (rows.clone(), Some("- 都用强")));
        assert_eq!(confirmed_rows(t.path()), Some(rows.clone()));
        // The Host edits the rows: no longer confirmed.
        let text = std::fs::read_to_string(t.path().join(FILE)).unwrap().replace("| H | 强 |", "| H | 顶级 |");
        std::fs::write(t.path().join(FILE), &text).unwrap();
        let v = read(t.path()).unwrap();
        assert!(!v.confirmed);
        assert_eq!(confirmed_rows(t.path()), None);
        // The rules alone change nothing of the confirmation.
        let Write::Done(v) = set(t.path(), &v.rev, &Change { uses: Some("- 难的用顶级".into()), ..Change::default() }).unwrap() else { panic!() };
        assert!(!v.confirmed);
        let Write::Done(v) = set(t.path(), &v.rev, &Change { confirm: true, ..Change::default() }).unwrap() else { panic!() };
        assert!(v.confirmed);
        let Write::Done(v) = set(t.path(), &v.rev, &Change { uses: Some("- 难的用强".into()), ..Change::default() }).unwrap() else { panic!() };
        assert!(v.confirmed, "the rules are the Host's own");
    }

    #[test]
    fn set_refuses_what_cannot_be_confirmed() {
        let t = host();
        std::fs::write(t.path().join(FILE), "| x | y | H | 什么 |\n| a | b | H | 强 |\n").unwrap();
        let rev = read(t.path()).unwrap().rev;
        assert!(set(t.path(), &rev, &Change { confirm: true, ..Change::default() }).unwrap_err().contains("读不懂"));
        assert!(set(t.path(), &rev, &Change::default()).is_err());
        let empty = Change { rows: Some(vec![]), confirm: true, ..Change::default() };
        assert!(set(t.path(), &rev, &empty).is_err());
        let twice = Change { rows: Some(vec![row("a", "b", "H", "strong"), row("a", "b", "H", "mid")]), ..Change::default() };
        assert!(set(t.path(), &rev, &twice).unwrap_err().contains("重"));
        // Nothing of it was written.
        assert_eq!(read(t.path()).unwrap().rev, rev);
        // Rows are not written over lines not read, unless asked to drop them (「删掉读不懂的行」).
        let rows = Change { rows: Some(vec![row("a", "b", "H", "strong")]), ..Change::default() };
        assert!(set(t.path(), &rev, &rows).unwrap_err().contains("读不懂"));
        assert_eq!(read(t.path()).unwrap().rev, rev);
        // The rules alone may be written.
        let Write::Done(v) = set(t.path(), &rev, &Change { uses: Some("- 都用强".into()), ..Change::default() }).unwrap() else { panic!() };
        assert_eq!(v.policy.errors.len(), 1);
        let drop = Change { rows: Some(vec![row("a", "b", "H", "strong")]), confirm: true, drop_unreadable: true, ..Change::default() };
        let Write::Done(v) = set(t.path(), &v.rev, &drop).unwrap() else { panic!() };
        assert!(v.confirmed && v.policy.errors.is_empty(), "{v:?}");
        assert_eq!(v.policy.uses.as_deref(), Some("- 都用强"));
    }

    #[test]
    fn rows_as_sent() {
        let ok = Row::of_json(&serde_json::json!({"vendor": "Anthropic", "model": "claude-opus-5-5", "effort": "high", "tier": "强"})).unwrap();
        assert_eq!(ok, row("anthropic", "claude-opus-5-5", "H", "strong"));
        assert!(Row::of_json(&serde_json::json!({"vendor": "x", "model": "y", "effort": "H"})).is_err());
        assert_eq!(ok.json(), serde_json::json!({"vendor": "anthropic", "model": "claude-opus-5-5", "effort": "H", "tier": "strong"}));
    }

    #[test]
    fn status_line_tells_the_host() {
        let t = host();
        let (line, v) = status(t.path());
        assert!(line.contains("还没有 MODELS.md") && line.contains("强档 · H"), "{line}");
        assert_eq!(v["exists"], false);
        ensure_draft(t.path()).unwrap();
        let (line, v) = status(t.path());
        assert!(line.contains("草稿") && line.contains("还没确认") && line.contains("Host 设置"), "{line}");
        assert_eq!((&v["draft"], &v["confirmed"], &v["rows"]), (&serde_json::json!(true), &serde_json::json!(false), &serde_json::json!(16)));
        let rev = read(t.path()).unwrap().rev;
        set(t.path(), &rev, &Change { confirm: true, ..Change::default() }).unwrap();
        let (line, _) = status(t.path());
        assert!(line.contains("东家确认过") && line.contains("16"), "{line}");
        let text = std::fs::read_to_string(t.path().join(FILE)).unwrap().replace("\n\n## 哪类活用哪一档", "\n| x | y | H | 什么 |\n\n## 哪类活用哪一档");
        std::fs::write(t.path().join(FILE), text).unwrap();
        let (line, v) = status(t.path());
        assert!(line.contains("东家确认过") && line.contains("读不懂"), "{line}");
        assert_eq!(v["errors"][0]["line"], 23);
    }
}
