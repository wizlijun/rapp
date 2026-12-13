//! `rapp gather add|link|move|ls|watch` (project-canvas spec §6.3): parsing the command line and
//! building the records. What a record leaves out (`id`, `by.device`, `by.who` when not given,
//! `by.name`, `ref.session`) the local service fills before it checks (plan P3); `at` is always set here.

use crate::center::Why;
use crate::ctx_store::{pick, Pick, Project};
use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::say;
use rapp_gather::MAX_RECORDS;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Layer {
    Project,
    /// The default (spec §6.3): a wrong guess only shows the writer one more card.
    #[default]
    Personal,
}

impl Layer {
    pub fn word(self) -> &'static str {
        match self {
            Layer::Project => "project",
            Layer::Personal => "personal",
        }
    }

    fn parse(s: &str) -> Result<Layer, String> {
        match s {
            "project" => Ok(Layer::Project),
            "personal" => Ok(Layer::Personal),
            _ => Err(format!("--layer 只能是 project 或 personal，不是：{s}")),
        }
    }
}

/// `add` with options; `scope` is what was written (a name or an id), resolved later.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AddArgs {
    pub scope: String,
    pub layer: Layer,
    pub kind: String,
    pub title: String,
    pub key: Option<String>,
    pub state: Option<String>,
    pub text: Option<String>,
    pub url: Option<String>,
    pub file: Option<String>,
    pub commit: Option<String>,
    pub src: Option<String>,
    pub at: Option<u64>,
    pub until: Option<u64>,
    pub value: Option<f64>,
    pub unit: Option<String>,
    pub who: Option<String>,
    /// `--session <设备>/<终端>` or `<终端>`: the record's `ref.session` (plan A20), resolved by the service.
    pub session: Option<String>,
    pub strict: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LsArgs {
    pub scope: String,
    pub layer: Option<Layer>,
    pub kind: Vec<String>,
    /// A prefix of `key` (plan P5).
    pub key: Option<String>,
    /// Seconds back from now.
    pub last: Option<u64>,
    pub md: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// Boxed as `host_cron` does: the other commands are much smaller.
    Add(Box<AddArgs>),
    /// One JSON record a line on stdin; `scope` fills records that have none.
    AddStdin { scope: Option<String>, session: Option<String>, strict: bool },
    Link { scope: String, from: String, to: String, rel: String, text: Option<String>, layer: Layer, strict: bool },
    Move { id: String, layer: Layer },
    Ls(LsArgs),
    Watch { scope: String },
}

/// Options that take a value, and those that do not.
const VALUED: &[&str] = &[
    "--scope", "--layer", "--kind", "--title", "--key", "--state", "--text", "--url", "--file", "--commit", "--src", "--at",
    "--until", "--value", "--unit", "--who", "--from", "--to", "--rel", "--last", "--session",
];
const FLAGS: &[&str] = &["--json", "--strict", "--stdin", "--md"];

/// What each command takes, besides `--json`.
fn takes(sub: &str) -> &'static [&'static str] {
    match sub {
        "add" => &[
            "--scope", "--layer", "--kind", "--title", "--key", "--state", "--text", "--url", "--file", "--commit", "--src", "--at",
            "--until", "--value", "--unit", "--who", "--session", "--strict", "--stdin",
        ],
        "link" => &["--scope", "--from", "--to", "--rel", "--text", "--layer", "--strict"],
        "move" => &["--layer"],
        "ls" => &["--scope", "--layer", "--kind", "--key", "--last", "--md"],
        _ => &["--scope"],
    }
}

/// The options as written, in order; a repeated one keeps its last value, except `ls --kind`.
struct Opts {
    vals: Vec<(&'static str, String)>,
    flags: Vec<&'static str>,
    words: Vec<String>,
}

impl Opts {
    fn get(&self, k: &str) -> Option<String> {
        self.vals.iter().rev().find(|(o, _)| *o == k).map(|(_, v)| v.clone())
    }

    fn all(&self, k: &str) -> Vec<String> {
        self.vals.iter().filter(|(o, _)| *o == k).map(|(_, v)| v.clone()).collect()
    }

    fn need(&self, k: &str) -> Result<String, String> {
        self.get(k).ok_or_else(|| format!("要写 {k}"))
    }

    fn has(&self, f: &str) -> bool {
        self.flags.contains(&f)
    }
}

fn opts(sub: &str, args: &[String]) -> Result<Opts, String> {
    let mut o = Opts { vals: vec![], flags: vec![], words: vec![] };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !a.starts_with("--") {
            o.words.push(a.clone());
            continue;
        }
        let known = VALUED.iter().chain(FLAGS).find(|k| **k == a.as_str());
        let Some(&k) = known else { return Err(format!("不认识的选项：{a}")) };
        if k != "--json" && !takes(sub).contains(&k) {
            return Err(format!("gather {sub} 不用 {k}"));
        }
        if FLAGS.contains(&k) {
            o.flags.push(k);
            continue;
        }
        // One that looks like another option is a missing value; "-3" is a value.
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

fn who(s: String) -> Result<String, String> {
    if matches!(s.as_str(), "host" | "person" | "program") {
        Ok(s)
    } else {
        Err(format!("--who 只能是 host、person 或 program，不是：{s}"))
    }
}

/// `gather add|link|move|ls|watch …`; the bool is `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (sub, rest) = args.split_first().ok_or("要写 add、link、move、ls 或 watch")?;
    let sub = sub.as_str();
    if !matches!(sub, "add" | "link" | "move" | "ls" | "watch") {
        return Err(format!("不认识的命令：gather {sub}"));
    }
    let o = opts(sub, rest)?;
    let json = o.has("--json");
    let strict = o.has("--strict");
    let layer = o.get("--layer").map(|l| Layer::parse(&l)).transpose()?;
    if let Some(w) = o.words.get(usize::from(sub == "move")) {
        return Err(format!("多写了：{w}"));
    }
    let what = match sub {
        "add" if o.has("--stdin") => {
            if let Some((k, _)) = o.vals.iter().find(|(k, _)| !matches!(*k, "--scope" | "--session")) {
                return Err(format!("用了 --stdin 就不要再写 {k}"));
            }
            What::AddStdin { scope: o.get("--scope"), session: o.get("--session"), strict }
        }
        "add" => {
            let t = now();
            let when = |k: &str| o.get(k).map(|v| parse_when(&v, t)).transpose();
            let value = match o.get("--value") {
                None => None,
                Some(v) => Some(v.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or(format!("--value 要写一个数，不是：{v}"))?),
            };
            let unit = o.get("--unit");
            if value.is_some() != unit.is_some() {
                return Err("--value 和 --unit 要一起写".into());
            }
            What::Add(Box::new(AddArgs {
                scope: o.need("--scope")?,
                layer: layer.unwrap_or_default(),
                kind: o.need("--kind")?,
                title: o.need("--title")?,
                key: o.get("--key"),
                state: o.get("--state"),
                text: o.get("--text"),
                url: o.get("--url"),
                file: o.get("--file"),
                commit: o.get("--commit"),
                src: o.get("--src"),
                at: when("--at")?,
                until: when("--until")?,
                value,
                unit,
                who: o.get("--who").map(who).transpose()?,
                session: o.get("--session"),
                strict,
            }))
        }
        "link" => What::Link {
            scope: o.need("--scope")?,
            from: o.need("--from")?,
            to: o.need("--to")?,
            rel: o.get("--rel").unwrap_or_else(|| "depends".into()),
            text: o.get("--text"),
            layer: layer.unwrap_or_default(),
            strict,
        },
        "move" => What::Move {
            id: o.words.first().ok_or("要写记录的 id")?.clone(),
            layer: layer.ok_or("要写 --layer project 或 --layer personal")?,
        },
        "ls" => {
            let md = o.has("--md");
            if md && json {
                return Err("--json 和 --md 只能选一个".into());
            }
            What::Ls(LsArgs {
                scope: o.need("--scope")?,
                layer,
                kind: o.all("--kind"),
                key: o.get("--key"),
                last: o.get("--last").map(|l| parse_last(&l)).transpose()?,
                md,
            })
        }
        _ => What::Watch { scope: o.need("--scope")? },
    };
    Ok((what, json))
}

/// A time on the command line (plan P5): Unix seconds, `now`, or RFC 3339.
pub fn parse_when(s: &str, now: u64) -> Result<u64, String> {
    if s == "now" {
        return Ok(now);
    }
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(n) = s.parse::<u64>() {
            return Ok(n);
        }
    }
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .and_then(|t| u64::try_from(t.timestamp()).ok())
        .ok_or_else(|| format!("时间要写 Unix 秒、now，或像 2026-12-13T20:00:00+09:00 这样，不是：{s}"))
}

/// `--last`: a positive number and m, h, d or w; in seconds.
pub fn parse_last(s: &str) -> Result<u64, String> {
    let bad = || format!("--last 要写成 30m、8h、7d、2w 这样，不是：{s}");
    let unit = match s.chars().last() {
        Some('m') => 60,
        Some('h') => 3600,
        Some('d') => 86_400,
        Some('w') => 604_800,
        _ => return Err(bad()),
    };
    let n = &s[..s.len() - 1];
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    n.parse::<u64>().ok().filter(|&n| n > 0).and_then(|n| n.checked_mul(unit)).ok_or_else(bad)
}

/// Puts `v` under `k` when there is one.
fn put<T: Into<Value>>(m: &mut Map<String, Value>, k: &str, v: Option<T>) {
    if let Some(v) = v {
        m.insert(k.into(), v.into());
    }
}

/// The record `add` sends: only what was given, `at` defaulting to `now`, `by` only with `--who`.
pub fn card(a: &AddArgs, scope_id: &str, now: u64) -> Map<String, Value> {
    let mut r = Map::new();
    r.insert("v".into(), json!(1));
    r.insert("at".into(), json!(a.at.unwrap_or(now)));
    r.insert("scope".into(), json!(scope_id));
    r.insert("layer".into(), json!(a.layer.word()));
    r.insert("kind".into(), json!(a.kind));
    r.insert("title".into(), json!(a.title));
    put(&mut r, "key", a.key.clone());
    put(&mut r, "state", a.state.clone());
    put(&mut r, "text", a.text.clone());
    put(&mut r, "until", a.until);
    put(&mut r, "value", a.value);
    put(&mut r, "unit", a.unit.clone());
    put(&mut r, "src", a.src.clone());
    let mut rf = Map::new();
    put(&mut rf, "url", a.url.clone());
    put(&mut rf, "file", a.file.clone());
    put(&mut rf, "commit", a.commit.clone());
    if !rf.is_empty() {
        r.insert("ref".into(), Value::Object(rf));
    }
    if let Some(w) = &a.who {
        r.insert("by".into(), json!({ "who": w }));
    }
    r
}

/// The record `link` sends: `from` → `to` with `rel`, at `now`.
pub fn link(scope_id: &str, from: &str, to: &str, rel: &str, text: Option<&str>, layer: Layer, now: u64) -> Map<String, Value> {
    let mut r = Map::new();
    r.insert("v".into(), json!(1));
    r.insert("type".into(), json!("link"));
    r.insert("at".into(), json!(now));
    r.insert("scope".into(), json!(scope_id));
    r.insert("layer".into(), json!(layer.word()));
    r.insert("link".into(), json!({ "from": from, "to": to, "rel": rel }));
    put(&mut r, "text", text);
    r
}

/// `RAPP_TERM`: set but empty is not being in a terminal.
pub fn session_env(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.is_empty())
}

type Rec = Map<String, Value>;

/// Same number as `out::exit_code("not_running")`: nothing was kept, or (`--strict`) nothing was sent.
const NOT_SENT: i32 = 3;
/// How long one IPC call may take; `gather_ls` waits up to 3 s for its pull first.
const CALL: Duration = Duration::from_secs(15);
pub(crate) const NO_SERVICE: &str = "连不上这台电脑的 rApp 服务";

/// `--scope`: `free` as it is; otherwise a project's name or the start of its id (as `rapp ctx`).
pub fn resolve_scope(word: &str, all: &[Project]) -> Result<String, String> {
    if word == "free" {
        return Ok(word.into());
    }
    let shown = say::plain(word);
    match pick(all, word) {
        Ok(p) => Ok(p.id.clone()),
        Err(Pick::Many(names)) => {
            let list: Vec<String> = names.iter().map(|n| format!("  {}", say::plain(n))).collect();
            Err(format!("{shown} 对上了不止一个项目，写全一点：\n{}", list.join("\n")))
        }
        Err(Pick::None) if all.is_empty() => Err(format!("不知道项目 {shown}。还没有项目。")),
        Err(Pick::None) => {
            let list: Vec<String> = all.iter().map(|p| format!("  {} ({})", say::plain(&p.name), p.id.chars().take(8).collect::<String>())).collect();
            Err(format!("不知道项目 {shown}。现有的项目：\n{}", list.join("\n")))
        }
    }
}

fn str_at<'a>(r: &'a Rec, path: &[&str]) -> &'a str {
    let mut v = r.get(path[0]);
    for k in &path[1..] {
        v = v.and_then(|v| v.get(k));
    }
    v.and_then(Value::as_str).unwrap_or("")
}

fn seq_of(r: &Rec) -> Option<u64> {
    r.get("seq").and_then(Value::as_u64)
}

fn at_of(r: &Rec) -> u64 {
    r.get("at").and_then(Value::as_u64).unwrap_or(0)
}

/// One row's cells: time, kind, state, title (marked when not sent or personal), who, where from.
fn row(r: &Rec, pending: &BTreeSet<String>, tz: &impl Fn(u64) -> String) -> [String; 6] {
    let (kind, state, mut title) = if rapp_gather::is_link(r) {
        let l = |k| str_at(r, &["link", k]);
        ("关系".to_string(), l("rel").to_string(), format!("{} → {}", l("from"), l("to")))
    } else {
        (str_at(r, &["kind"]).to_string(), str_at(r, &["state"]).to_string(), str_at(r, &["title"]).to_string())
    };
    if pending.contains(str_at(r, &["id"])) {
        title.push_str("（未送出）");
    }
    if str_at(r, &["layer"]) == "personal" {
        title.push_str("（个人）");
    }
    let who = match str_at(r, &["by", "name"]) {
        "" => str_at(r, &["by", "who"]),
        n => n,
    };
    let from: Vec<&str> = ["url", "file", "commit"].iter().map(|k| str_at(r, &["ref", k])).filter(|s| !s.is_empty()).collect();
    [tz(at_of(r)), kind, state, title, who.to_string(), from.join(" ")]
}

/// One line, nothing that moves the cursor.
fn flat(s: &str) -> String {
    say::plain(&s.replace(['\n', '\r'], " "))
}

/// `ls --md`: a Markdown table, `|` escaped and new lines made spaces.
pub fn md_table(recs: &[Rec], pending: &BTreeSet<String>, tz: impl Fn(u64) -> String) -> String {
    let mut out = String::from("| 时间 | 种类 | 状态 | 标题 | 谁 | 出处 |\n| --- | --- | --- | --- | --- | --- |\n");
    for r in recs {
        let cells: Vec<String> = row(r, pending, &tz).iter().map(|c| flat(c).replace('|', "\\|")).collect();
        out.push_str(&format!("| {} |\n", cells.join(" | ")));
    }
    out
}

/// `ls` for people: one record a line, `MM-DD HH:MM  种类  状态  标题  谁` (`tz` gives the time).
pub fn text_lines(recs: &[Rec], pending: &BTreeSet<String>, tz: impl Fn(u64) -> String) -> String {
    let rows: Vec<Vec<String>> = recs.iter().map(|r| row(r, pending, &tz)[..5].iter().map(|c| flat(c)).collect()).collect();
    say::columns(&rows)
}

/// What `ls` shows (plan P5–P6): never `gone`; `--layer`, `--kind`, `--key` (a prefix) and `--last`.
/// For people newest first; for `--json` by `seq`, the ones not sent yet (no `seq`) last.
pub fn filter(recs: Vec<Rec>, a: &LsArgs, now: u64, json: bool) -> Vec<Rec> {
    let since = a.last.map(|l| now.saturating_sub(l));
    let mut out: Vec<Rec> = recs
        .into_iter()
        .filter(|r| r.get("gone") != Some(&Value::Bool(true)))
        .filter(|r| a.layer.is_none_or(|l| str_at(r, &["layer"]) == l.word()))
        .filter(|r| a.kind.is_empty() || a.kind.iter().any(|k| k == str_at(r, &["kind"])))
        .filter(|r| a.key.as_deref().is_none_or(|k| r.get("key").and_then(Value::as_str).is_some_and(|rk| rk.starts_with(k))))
        .filter(|r| since.is_none_or(|s| at_of(r) >= s))
        .collect();
    if json {
        out.sort_by_key(|r| (seq_of(r).is_none(), seq_of(r)));
    } else {
        // Reversed first: among equals the one listed later (added later) comes first.
        out.reverse();
        out.sort_by_key(|r| std::cmp::Reverse((at_of(r), seq_of(r).unwrap_or(u64::MAX))));
    }
    out
}

/// The line above `ls` when what it lists is only what this device has; None when it came from the center service.
pub fn local_note(r: &Value, tz: impl Fn(u64) -> String) -> Option<String> {
    if r["from"] == "center" {
        return None;
    }
    Some(match (r["why"].as_str(), r["synced_at"].as_u64()) {
        (Some("too_old"), _) => "中心服务版本旧，还不能用，下面是本机有的".into(),
        (Some("no_center"), _) => "没有中心服务，下面是本机有的".into(),
        (_, Some(t)) => format!("连不上中心服务，下面是本机有的，截至 {}", tz(t)),
        (_, None) => "连不上中心服务，下面是本机有的，还没有从中心服务取到过".into(),
    })
}

/// The record as the local service will check it, with what it fills (plan P3) standing in: a bad record is
/// refused here and never reaches the queue (spec §6.2). The service checks again after its own fill.
fn precheck(r: &Rec) -> Result<(), String> {
    let mut c = r.clone();
    c.remove("seq");
    c.entry("id").or_insert(json!("rapp-check"));
    if let Value::Object(by) = c.entry("by").or_insert_with(|| json!({})) {
        by.entry("device").or_insert(json!("rapp-check"));
        by.entry("who").or_insert(json!("person"));
    }
    rapp_gather::check(&c).map_err(|b| b.why)
}

/// `add --stdin`: one JSON object a line, blank lines skipped; `scope` replaces each one's. A line that is not
/// a JSON object is an error naming it.
fn stdin_records(s: &str, scope: Option<&str>) -> Result<Vec<Rec>, String> {
    let mut out = Vec::new();
    for (i, line) in s.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(Value::Object(mut r)) = serde_json::from_str::<Value>(line) else {
            return Err(format!("第 {} 行读不懂：要一行一条 JSON 记录", i + 1));
        };
        if let Some(sc) = scope {
            r.insert("scope".into(), json!(sc));
        }
        out.push(r);
    }
    Ok(out)
}

/// `watch`: the records not seen before, or whose `seq` changed; one just sent (no `seq` to one) is the same record.
fn news(seen: &mut HashMap<String, Option<u64>>, recs: Vec<Rec>) -> Vec<Rec> {
    let mut out = Vec::new();
    for r in recs {
        let id = str_at(&r, &["id"]).to_string();
        let seq = seq_of(&r);
        let new = match seen.get(&id) {
            None => true,
            Some(None) => false,
            Some(before) => *before != seq,
        };
        seen.insert(id, seq);
        if new {
            out.push(r);
        }
    }
    out
}

/// What `watch` prints of `news`: for `--json` every one (an agent needs to see what went); for people one line each,
/// not the `gone` ones (`ls` does not show them either).
fn watch_out(news: Vec<Rec>, pending: &BTreeSet<String>, json: bool, tz: impl Fn(u64) -> String) -> String {
    let mut s = String::new();
    for r in news {
        if json {
            s.push_str(&format!("{}\n", Value::Object(r)));
        } else if r.get("gone") != Some(&Value::Bool(true)) {
            s.push_str(&text_lines(&[r], pending, &tz));
        }
    }
    s
}

/// What `add`, `link` and `move` end with: the line on stdout (`--json`), the one on stderr, and the exit code.
#[derive(Debug, PartialEq)]
struct Said {
    stdout: Option<Value>,
    stderr: Option<&'static str>,
    code: i32,
}

/// `why`: what the local service said (`queued`, `no_center`, `too_old`…); None: there is no service. `ids`: what
/// was kept. Kept but not sent is said on stderr for people, and with `--strict` also for `--json` and exits
/// `NOT_SENT`. Nothing to hand over (`add --stdin` with no records) is queued: nothing waits.
fn said(why: Option<&str>, ids: &[Value], json: bool, strict: bool) -> Said {
    let Some(why) = why else {
        return Said { stdout: json.then(|| json!({"sink": false, "why": "no_service", "ids": ids})), stderr: Some(NO_SERVICE), code: NOT_SENT };
    };
    let sent = why == "queued";
    let stderr = (!sent && (strict || !json)).then_some(match why {
        "no_center" => "记在本机了：没有中心服务可收",
        "too_old" => "记在本机了：中心服务版本旧，还不能用",
        _ => "记在本机了，还没有送出",
    });
    Said { stdout: json.then(|| json!({"sink": sent, "why": why, "ids": ids})), stderr, code: if strict && !sent { NOT_SENT } else { 0 } }
}

/// IPC `gather_add`; `session` is `RAPP_TERM`, `who` is `--who`, `for_session` is `--session` as written.
fn add_cmd(recs: &[Rec], session: Option<&str>, who: Option<&str>, for_session: Option<&str>) -> Value {
    let mut c = json!({"cmd": "gather_add", "records": recs});
    if let Some(s) = session {
        c["session"] = json!(s);
    }
    if let Some(w) = who {
        c["who"] = json!(w);
    }
    if let Some(s) = for_session {
        c["for_session"] = json!(s);
    }
    c
}

fn local_time(secs: u64, f: &str) -> String {
    i64::try_from(secs)
        .ok()
        .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map_or_else(String::new, |t| t.with_timezone(&chrono::Local).format(f).to_string())
}

fn short_time(secs: u64) -> String {
    local_time(secs, "%m-%d %H:%M")
}

pub(crate) fn long_time(secs: u64) -> String {
    local_time(secs, "%Y-%m-%d %H:%M")
}

/// `--scope` made a `scope`; a word that names no single project ends the command. Without the center
/// service the project table is this device's copy.
async fn scope_id(out: Out, word: &str) -> String {
    if word == "free" {
        return word.into();
    }
    let center = crate::center::url().await;
    let (all, unasked) = crate::ctx::known_projects(&rapp_net::config::home(), &center).await;
    resolve_scope(word, &all).unwrap_or_else(|m| match unasked {
        Some(why @ (Why::Offline(_) | Why::Reply(_) | Why::TooOld)) => {
            out.fail("failed", &format!("问不到中心服务的项目（{}），只查了这台电脑上的。\n{m}", say::plain(&why.to_string())), None)
        }
        _ => out.fail("failed", &m, None),
    })
}

/// Records out of a `gather_ls` reply, and the ids not sent yet.
fn listed(r: &Value) -> (Vec<Rec>, BTreeSet<String>) {
    let recs = r["records"].as_array().into_iter().flatten().filter_map(|v| v.as_object().cloned()).collect();
    let pending = r["pending"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
    (recs, pending)
}

pub(crate) async fn ls_call(scope: Option<&str>) -> Result<Value, Gone> {
    let mut c = json!({"cmd": "gather_ls"});
    if let Some(s) = scope {
        c["scope"] = json!(s);
    }
    ipc::call(c, CALL).await
}

/// Hands `recs` to the local service, at most `MAX_RECORDS` an IPC call, and says where they went.
async fn give(out: Out, recs: Vec<Rec>, who: Option<&str>, session: Option<&str>, for_session: Option<&str>, strict: bool) -> ! {
    for (i, r) in recs.iter().enumerate() {
        if let Err(why) = precheck(r) {
            let at = if recs.len() > 1 { format!("第 {} 条", i + 1) } else { String::new() };
            out.fail("bad_record", &format!("没有记下：{at}不合格，{}", say::plain(&why)), None);
        }
    }
    let mut ids: Vec<Value> = Vec::new();
    let mut why = String::from("queued");
    for batch in recs.chunks(MAX_RECORDS) {
        let part = if ids.is_empty() { String::new() } else { format!("前 {} 条记下了，后面的", ids.len()) };
        match ipc::call(add_cmd(batch, session, who, for_session), CALL).await {
            Ok(r) if r["ok"] == true => {
                ids.extend(r["ids"].as_array().cloned().unwrap_or_default());
                if r["why"] != "queued" {
                    why = r["why"].as_str().unwrap_or("not_sent").to_string();
                }
            }
            Ok(r) => out.fail("failed", &format!("{part}没有记下：{}", say::plain(r["error"].as_str().unwrap_or(""))), None),
            Err(Gone) => {
                let s = said(None, &ids, out.json, strict);
                if let Some(v) = s.stdout {
                    println!("{v}");
                }
                eprintln!("{part}没有记下：{}", s.stderr.unwrap_or(NO_SERVICE));
                std::process::exit(s.code)
            }
        }
    }
    let s = said(Some(&why), &ids, out.json, strict);
    if let Some(v) = s.stdout {
        println!("{v}");
    }
    if let Some(e) = s.stderr {
        eprintln!("{e}");
    }
    std::process::exit(s.code)
}

async fn ls(out: Out, a: LsArgs) -> ! {
    let scope = scope_id(out, &a.scope).await;
    let r = match ls_call(Some(&scope)).await {
        Ok(r) if r["ok"] == true => r,
        Ok(r) => out.fail("failed", &format!("没有列出来：{}", say::plain(r["error"].as_str().unwrap_or(""))), None),
        Err(Gone) => out.fail("not_running", NO_SERVICE, None),
    };
    let (recs, pending) = listed(&r);
    let note = local_note(&r, long_time);
    let shown = filter(recs, &a, now(), out.json);
    if out.json {
        if let Some(n) = note {
            eprintln!("{n}");
        }
        for r in shown {
            println!("{}", Value::Object(r));
        }
        std::process::exit(0)
    }
    let mut s = note.map(|n| format!("{n}\n\n")).unwrap_or_default();
    if shown.is_empty() {
        s.push_str("还没有记录\n");
    } else if a.md {
        s.push_str(&md_table(&shown, &pending, long_time));
    } else {
        s.push_str(&text_lines(&shown, &pending, short_time));
    }
    print!("{s}");
    std::process::exit(0)
}

async fn move_to(out: Out, id: &str, layer: Layer) -> ! {
    let r = match ls_call(None).await {
        Ok(r) if r["ok"] == true => r,
        Ok(r) => out.fail("failed", &format!("没有找到：{}", say::plain(r["error"].as_str().unwrap_or(""))), None),
        Err(Gone) => out.fail("not_running", NO_SERVICE, None),
    };
    let Some(mut rec) = listed(&r).0.into_iter().find(|r| str_at(r, &["id"]) == id) else {
        out.fail("failed", &format!("没有这条记录：{}", say::plain(id)), None)
    };
    rec.insert("layer".into(), json!(layer.word()));
    rec.remove("seq");
    give(out, vec![rec], None, None, None, false).await
}

/// Prints what comes in, once a second, until stopped; a service that does not answer is asked again in 2 s.
async fn watch(out: Out, word: &str) -> ! {
    let scope = scope_id(out, word).await;
    let mut seen: Option<HashMap<String, Option<u64>>> = None;
    loop {
        let r = match ls_call(Some(&scope)).await {
            Ok(r) if r["ok"] == true => r,
            _ => {
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };
        let (mut recs, pending) = listed(&r);
        recs.sort_by_key(|r| (seq_of(r).is_none(), seq_of(r)));
        match seen.as_mut() {
            None => {
                let mut s = HashMap::new();
                news(&mut s, recs);
                seen = Some(s);
            }
            Some(s) => {
                print!("{}", watch_out(news(s, recs), &pending, out.json, short_time));
                let _ = std::io::Write::flush(&mut std::io::stdout());
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    let session = session_env(std::env::var("RAPP_TERM").ok());
    match what {
        What::Add(a) => {
            let scope = scope_id(out, &a.scope).await;
            give(out, vec![card(&a, &scope, now())], a.who.as_deref(), session.as_deref(), a.session.as_deref(), a.strict).await
        }
        What::AddStdin { scope, session: for_session, strict } => {
            let mut text = String::new();
            if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut text) {
                out.fail("failed", &format!("读不了输入：{e}"), None);
            }
            let scope = match scope {
                Some(w) => Some(scope_id(out, &w).await),
                None => None,
            };
            // No records (empty, or blank lines only) is nothing to do: `give` says so as queued and exits 0.
            let recs = stdin_records(&text, scope.as_deref()).unwrap_or_else(|m| out.fail("usage", &format!("什么都没有记：{m}"), None));
            give(out, recs, None, session.as_deref(), for_session.as_deref(), strict).await
        }
        What::Link { scope, from, to, rel, text, layer, strict } => {
            let scope = scope_id(out, &scope).await;
            give(out, vec![link(&scope, &from, &to, &rel, text.as_deref(), layer, now())], None, session.as_deref(), None, strict).await
        }
        What::Move { id, layer } => move_to(out, &id, layer).await,
        What::Ls(a) => ls(out, a).await,
        What::Watch { scope } => watch(out, &scope).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn p(line: &str) -> Result<(What, bool), String> {
        parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn parses_add_with_flags() {
        let (w, json) =
            parse(&s(&["add", "--scope", "rapp", "--kind", "delivery", "--title", "做完了", "--state", "done", "--url", "https://x", "--json"]))
                .unwrap();
        assert!(json);
        let What::Add(a) = w else { panic!("not add: {w:?}") };
        assert_eq!(a.layer, Layer::Personal);
        assert_eq!((a.scope.as_str(), a.kind.as_str(), a.title.as_str()), ("rapp", "delivery", "做完了"));
        assert_eq!(a.state.as_deref(), Some("done"));
        assert_eq!(a.url.as_deref(), Some("https://x"));
        assert_eq!((a.key, a.text, a.who, a.at, a.value), (None, None, None, None, None));
        assert!(!a.strict);

        let (w, _) = p("add --scope rapp --kind item --title t --layer project --who host --at 1797150000 --until now --strict").unwrap();
        let What::Add(a) = w else { panic!() };
        assert_eq!(a.layer, Layer::Project);
        assert_eq!(a.who.as_deref(), Some("host"));
        assert_eq!(a.at, Some(1_797_150_000));
        assert!(a.until.is_some_and(|u| u > 1_797_150_000));
        assert!(a.strict);

        assert_eq!(p("add --stdin --scope rapp --strict"), Ok((What::AddStdin { scope: Some("rapp".into()), session: None, strict: true }, false)));
        assert_eq!(p("add --stdin --json"), Ok((What::AddStdin { scope: None, session: None, strict: false }, true)));
        assert!(p("add --stdin --title t").is_err());
    }

    #[test]
    fn parses_session() {
        let (w, _) = p("add --scope rapp --kind delivery --title t --session 462920235/term:pty:7").unwrap();
        let What::Add(a) = w else { panic!() };
        assert_eq!(a.session.as_deref(), Some("462920235/term:pty:7"));
        assert_eq!(
            p("add --stdin --session term:pty:7"),
            Ok((What::AddStdin { scope: None, session: Some("term:pty:7".into()), strict: false }, false))
        );
        assert!(p("link --scope rapp --from a --to b --session x").is_err());
        let r = vec![rec(json!({"x":1}))];
        assert_eq!(add_cmd(&r, None, None, Some("mac-b/term:pty:7"))["for_session"], json!("mac-b/term:pty:7"));
        assert!(add_cmd(&r, None, None, None).get("for_session").is_none());
    }

    #[test]
    fn value_needs_unit() {
        assert!(p("add --scope rapp --kind testrun --title t --value 0.93").is_err());
        assert!(p("add --scope rapp --kind testrun --title t --unit %").is_err());
        assert!(p("add --scope rapp --kind testrun --title t --value abc --unit %").is_err());
        let (w, _) = p("add --scope rapp --kind testrun --title t --value 0.93 --unit %").unwrap();
        let What::Add(a) = w else { panic!() };
        assert_eq!((a.value, a.unit.as_deref()), (Some(0.93), Some("%")));
    }

    #[test]
    fn parses_link_move_ls_watch() {
        assert_eq!(
            p("link --scope rapp --from a --to b"),
            Ok((
                What::Link { scope: "rapp".into(), from: "a".into(), to: "b".into(), rel: "depends".into(), text: None, layer: Layer::Personal, strict: false },
                false
            ))
        );
        assert_eq!(
            p("link --scope rapp --from a --to b --rel parent --text 属于 --layer project --json"),
            Ok((
                What::Link { scope: "rapp".into(), from: "a".into(), to: "b".into(), rel: "parent".into(), text: Some("属于".into()), layer: Layer::Project, strict: false },
                true
            ))
        );
        assert_eq!(p("move m1-1797150000-a1b2c3 --layer project"), Ok((What::Move { id: "m1-1797150000-a1b2c3".into(), layer: Layer::Project }, false)));
        assert_eq!(
            p("ls --scope rapp --kind item --kind risk --last 7d --md"),
            Ok((
                What::Ls(LsArgs { scope: "rapp".into(), layer: None, kind: vec!["item".into(), "risk".into()], key: None, last: Some(604_800), md: true }),
                false
            ))
        );
        assert_eq!(
            p("ls --scope free --layer personal --key item: --json"),
            Ok((What::Ls(LsArgs { scope: "free".into(), layer: Some(Layer::Personal), kind: vec![], key: Some("item:".into()), last: None, md: false }), true))
        );
        assert_eq!(p("watch --scope rapp --json"), Ok((What::Watch { scope: "rapp".into() }, true)));
    }

    #[test]
    fn refuses_bad_usage() {
        for bad in [
            "",
            "push --scope rapp",
            "add --kind item --title t",
            "add --scope rapp --kind item",
            "add --scope rapp --title t",
            "add --scope rapp --kind item --title t --layer team",
            "add --scope rapp --kind item --title t --who robot",
            "add --scope rapp --kind item --title t --at 昨天",
            "add --scope rapp --kind item --title t --bogus",
            "add --scope rapp --kind item --title t extra",
            "add --scope --kind item --title t",
            "link --scope rapp --from a",
            "link --from a --to b",
            "move --layer project",
            "move a b --layer project",
            "move a",
            "move a --layer team",
            "ls --scope rapp --json --md",
            "ls --kind item",
            "ls --scope rapp --last 7",
            "ls --scope rapp --title t",
            "watch",
            "watch --scope rapp --md",
        ] {
            assert!(p(bad).is_err(), "{bad:?} was taken");
        }
    }

    #[test]
    fn when_formats() {
        assert_eq!(parse_when("now", 100), Ok(100));
        assert_eq!(parse_when("1797150000", 100), Ok(1_797_150_000));
        assert_eq!(parse_when("2026-12-13T20:00:00+09:00", 100), Ok(1_797_159_600));
        assert_eq!(parse_when("2026-12-13T11:00:00Z", 100), Ok(1_797_159_600));
        assert!(parse_when("昨天", 100).is_err());
        assert!(parse_when("-5", 100).is_err());
        assert!(parse_when("1969-12-31T23:59:59Z", 100).is_err());
        assert_eq!(parse_last("30m"), Ok(1800));
        assert_eq!(parse_last("8h"), Ok(28_800));
        assert_eq!(parse_last("7d"), Ok(604_800));
        assert_eq!(parse_last("2w"), Ok(1_209_600));
        for bad in ["7", "d", "0d", "7y", "-1d", "99999999999999999999w"] {
            assert!(parse_last(bad).is_err(), "{bad}");
        }
    }

    /// What the local service fills before checking (plan P3).
    fn filled(mut r: Map<String, Value>) -> Map<String, Value> {
        r.insert("id".into(), json!("250068177-1797150000-a1b2c3"));
        let by = r.entry("by").or_insert_with(|| json!({})).as_object_mut().unwrap();
        by.insert("device".into(), json!("250068177"));
        by.entry("who").or_insert(json!("person"));
        r
    }

    #[test]
    fn card_shape() {
        let a = AddArgs {
            scope: "rapp".into(),
            kind: "delivery".into(),
            title: "做完了".into(),
            state: Some("done".into()),
            url: Some("https://x".into()),
            ..AddArgs::default()
        };
        let r = card(&a, "proj-1", 1_797_150_000);
        assert_eq!(
            Value::Object(r.clone()),
            json!({"v":1,"at":1_797_150_000u64,"scope":"proj-1","layer":"personal","kind":"delivery","title":"做完了","state":"done","ref":{"url":"https://x"}})
        );
        assert_eq!(rapp_gather::check(&filled(r)).map_err(|b| b.why), Ok(()));

        let a = AddArgs {
            scope: "rapp".into(),
            layer: Layer::Project,
            kind: "testrun".into(),
            title: "回归".into(),
            key: Some("testrun:42".into()),
            text: Some("全过".into()),
            file: Some("report.html".into()),
            commit: Some("499576b4".into()),
            src: Some("ci".into()),
            at: Some(5),
            until: Some(9),
            value: Some(0.93),
            unit: Some("%".into()),
            who: Some("host".into()),
            ..AddArgs::default()
        };
        let r = card(&a, "proj-1", 1_797_150_000);
        assert_eq!(r["at"], json!(5));
        assert_eq!(r["until"], json!(9));
        assert_eq!(r["value"], json!(0.93));
        assert_eq!(r["layer"], json!("project"));
        assert_eq!(r["by"], json!({"who":"host"}));
        assert_eq!(r["ref"], json!({"file":"report.html","commit":"499576b4"}));
        assert_eq!((r["key"].as_str(), r["text"].as_str(), r["src"].as_str(), r["unit"].as_str()), (Some("testrun:42"), Some("全过"), Some("ci"), Some("%")));
        assert_eq!(rapp_gather::check(&filled(r)).map_err(|b| b.why), Ok(()));

        let l = link("proj-1", "item:1", "item:2", "depends", None, Layer::Personal, 7);
        assert_eq!(Value::Object(l.clone()), json!({"v":1,"type":"link","at":7,"scope":"proj-1","layer":"personal","link":{"from":"item:1","to":"item:2","rel":"depends"}}));
        assert!(rapp_gather::is_link(&l));
        assert_eq!(rapp_gather::check(&filled(l)).map_err(|b| b.why), Ok(()));
        let l = link("free", "a", "b", "parent", Some("属于"), Layer::Personal, 7);
        assert_eq!(l["text"], json!("属于"));
        assert_eq!(rapp_gather::check(&filled(l)).map_err(|b| b.why), Ok(()));
    }

    #[test]
    fn empty_rapp_term_is_no_session() {
        assert_eq!(session_env(Some("".into())), None);
        assert_eq!(session_env(None), None);
        assert_eq!(session_env(Some("term:pty:a".into())), Some("term:pty:a".into()));
    }

    fn rec(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn scope_by_name_and_free() {
        let all = vec![
            Project { id: "p1abcd".into(), name: "rapp".into() },
            Project { id: "p2".into(), name: "dup".into() },
            Project { id: "p3".into(), name: "dup".into() },
        ];
        assert_eq!(resolve_scope("rapp", &all), Ok("p1abcd".into()));
        assert_eq!(resolve_scope("p1ab", &all), Ok("p1abcd".into()));
        assert_eq!(resolve_scope("free", &all), Ok("free".into()));
        assert_eq!(resolve_scope("free", &[]), Ok("free".into()));
        let e = resolve_scope("dup", &all).unwrap_err();
        assert!(e.contains("dup (p2)") && e.contains("dup (p3)"), "{e}");
        let e = resolve_scope("nope", &all).unwrap_err();
        assert!(e.contains("不知道项目 nope") && e.contains("rapp (p1abcd)"), "{e}");
        assert!(resolve_scope("nope", &[]).unwrap_err().contains("还没有项目"));
    }

    fn tz(at: u64) -> String {
        format!("T{at}")
    }

    #[test]
    fn md_table_escapes_and_marks() {
        let recs = vec![
            rec(json!({"id":"a","at":1,"scope":"p","layer":"project","kind":"item","state":"doing","title":"a|b\nc","by":{"device":"d","who":"host","name":"Host 1"},"ref":{"url":"https://x/1"},"seq":4})),
            rec(json!({"id":"b","at":2,"scope":"p","layer":"personal","kind":"note","title":"想法","by":{"device":"d","who":"person"}})),
        ];
        let pending: BTreeSet<String> = ["b".to_string()].into();
        let md = md_table(&recs, &pending, tz);
        let lines: Vec<&str> = md.lines().collect();
        assert_eq!(lines[0], "| 时间 | 种类 | 状态 | 标题 | 谁 | 出处 |");
        assert_eq!(lines[1], "| --- | --- | --- | --- | --- | --- |");
        assert_eq!(lines[2], "| T1 | item | doing | a\\|b c | Host 1 | https://x/1 |");
        assert_eq!(lines[3], "| T2 | note |  | 想法（未送出）（个人） | person |  |");
        assert_eq!(lines.len(), 4);

        let t = text_lines(&recs, &pending, tz);
        let tl: Vec<&str> = t.lines().collect();
        assert_eq!(tl.len(), 2);
        assert!(tl[0].starts_with("T1  item  doing  a|b c") && tl[0].ends_with("Host 1"), "{t}");
        assert!(tl[1].contains("想法（未送出）（个人）") && tl[1].ends_with("person"), "{t}");
        // A link reads as one: from → to.
        let l = rec(json!({"id":"l","at":3,"scope":"p","layer":"project","type":"link","link":{"from":"item:1","to":"item:2","rel":"depends"},"by":{"device":"d","who":"host"},"seq":5}));
        let t = text_lines(&[l], &BTreeSet::new(), tz);
        assert!(t.contains("关系") && t.contains("depends") && t.contains("item:1 → item:2"), "{t}");
    }

    fn ls(layer: Option<Layer>, kind: &[&str], key: Option<&str>, last: Option<u64>) -> LsArgs {
        LsArgs { scope: "p".into(), layer, kind: kind.iter().map(|k| k.to_string()).collect(), key: key.map(str::to_string), last, md: false }
    }

    fn ids(v: &[Map<String, Value>]) -> Vec<&str> {
        v.iter().map(|r| r["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn filter_rules() {
        let all = vec![
            rec(json!({"id":"old","at":100,"layer":"project","kind":"item","key":"item:1","seq":1})),
            rec(json!({"id":"gone","at":900,"layer":"project","kind":"item","key":"item:2","gone":true,"seq":2})),
            rec(json!({"id":"new","at":950,"layer":"personal","kind":"risk","key":"risk:1","seq":3})),
            rec(json!({"id":"mid","at":500,"layer":"project","kind":"item","key":"item:3","seq":5})),
            rec(json!({"id":"wait","at":400,"layer":"personal","kind":"item"})),
        ];
        let f = |a: &LsArgs, json: bool| filter(all.clone(), a, 1000, json);
        // Gone never shows; text newest first; json by seq, the unsent last.
        assert_eq!(ids(&f(&ls(None, &[], None, None), false)), ["new", "mid", "wait", "old"]);
        assert_eq!(ids(&f(&ls(None, &[], None, None), true)), ["old", "new", "mid", "wait"]);
        assert_eq!(ids(&f(&ls(None, &[], Some("item:"), None), true)), ["old", "mid"]);
        assert_eq!(ids(&f(&ls(None, &[], None, Some(600)), true)), ["new", "mid", "wait"]);
        assert_eq!(ids(&f(&ls(Some(Layer::Personal), &[], None, None), true)), ["new", "wait"]);
        assert_eq!(ids(&f(&ls(None, &["risk", "item"], None, Some(550)), true)), ["new", "mid"]);
        // At the same second: the later seq first, the unsent (added later still) before both, the last added first.
        let same = vec![
            rec(json!({"id":"s1","at":700,"seq":6})),
            rec(json!({"id":"s2","at":700,"seq":7})),
            rec(json!({"id":"p1","at":700})),
            rec(json!({"id":"p2","at":700})),
        ];
        assert_eq!(ids(&filter(same.clone(), &ls(None, &[], None, None), 1000, false)), ["p2", "p1", "s2", "s1"]);
        assert_eq!(ids(&filter(same, &ls(None, &[], None, None), 1000, true)), ["s1", "s2", "p1", "p2"]);
    }

    #[test]
    fn local_note_says_where_from() {
        assert_eq!(local_note(&json!({"from":"center","synced_at":5}), tz), None);
        assert_eq!(local_note(&json!({"from":"local","why":"too_old","synced_at":null}), tz).as_deref(), Some("中心服务版本旧，还不能用，下面是本机有的"));
        assert_eq!(local_note(&json!({"from":"local","why":"offline","synced_at":7}), tz).as_deref(), Some("连不上中心服务，下面是本机有的，截至 T7"));
        assert!(local_note(&json!({"from":"local","why":"offline","synced_at":null}), tz).unwrap().starts_with("连不上中心服务，下面是本机有的"));
        assert!(local_note(&json!({"from":"local","why":"no_center"}), tz).unwrap().contains("没有中心服务"));
    }

    #[test]
    fn checks_before_sending() {
        let a = AddArgs { kind: "item".into(), title: "t".into(), ..AddArgs::default() };
        assert_eq!(precheck(&card(&a, "free", 1)), Ok(()));
        let p = AddArgs { layer: Layer::Project, ..a.clone() };
        assert!(precheck(&card(&p, "free", 1)).is_err());
        let long = AddArgs { title: "字".repeat(81), ..a };
        assert!(precheck(&card(&long, "proj", 1)).is_err());
        // What the service fills is not asked of the command, but what is given is checked.
        let mut r = card(&AddArgs { kind: "item".into(), title: "t".into(), ..AddArgs::default() }, "proj", 1);
        r.insert("by".into(), json!({"who":"robot"}));
        assert!(precheck(&r).is_err());
    }

    #[test]
    fn stdin_lines() {
        let got = stdin_records("{\"a\":1}\n\n  \n{\"b\":2}\n", Some("p9")).unwrap();
        assert_eq!(got, vec![rec(json!({"a":1,"scope":"p9"})), rec(json!({"b":2,"scope":"p9"}))]);
        assert_eq!(stdin_records("{\"a\":1,\"scope\":\"x\"}\n", None).unwrap()[0]["scope"], json!("x"));
        let e = stdin_records("{\"a\":1}\n\n[1]\n", None).unwrap_err();
        assert!(e.contains("第 3 行"), "{e}");
        assert!(stdin_records("{\"a\":\n", None).unwrap_err().contains("第 1 行"));
    }

    #[test]
    fn watch_prints_new_and_changed() {
        let mut seen = HashMap::new();
        let r = |id: &str, seq: Option<u64>| {
            let mut m = rec(json!({"id": id}));
            if let Some(s) = seq {
                m.insert("seq".into(), json!(s));
            }
            m
        };
        assert_eq!(ids(&news(&mut seen, vec![r("a", Some(1)), r("b", None)])), ["a", "b"]);
        assert!(news(&mut seen, vec![r("a", Some(1)), r("b", None)]).is_empty());
        // Sent: the same record, not news. Replaced: news.
        assert!(news(&mut seen, vec![r("a", Some(1)), r("b", Some(2))]).is_empty());
        assert_eq!(ids(&news(&mut seen, vec![r("a", Some(3)), r("b", Some(2)), r("c", Some(4))])), ["a", "c"]);
        assert_eq!(ids(&news(&mut seen, vec![r("a", None)])), ["a"]);
    }

    #[test]
    fn watch_hides_gone_from_people_only() {
        let mut seen = HashMap::new();
        let recs = vec![
            rec(json!({"id":"a","at":1,"layer":"project","kind":"item","title":"在","by":{"who":"host"},"seq":1})),
            rec(json!({"id":"b","at":2,"layer":"project","kind":"item","title":"删了","gone":true,"by":{"who":"host"},"seq":2})),
        ];
        let got = news(&mut seen, recs);
        assert_eq!(ids(&got), ["a", "b"]);
        let text = watch_out(got.clone(), &BTreeSet::new(), false, tz);
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("在") && !text.contains("删了"), "{text}");
        let json_lines: Vec<Value> = watch_out(got, &BTreeSet::new(), true, tz).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(json_lines.iter().map(|v| v["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(json_lines[1]["gone"], json!(true));
    }

    /// What `add` shows for each answer of the local service, with and without `--json` and `--strict`.
    #[test]
    fn add_outcome_table() {
        let ids = [json!("d-1-a")];
        let out = |sink: bool, why: &str| Some(json!({"sink": sink, "why": why, "ids": ids}));
        let kept_no_center = Some("记在本机了：没有中心服务可收");
        let kept_old = Some("记在本机了：中心服务版本旧，还不能用");
        #[rustfmt::skip]
        let table: [(Option<&str>, bool, bool, Said); 16] = [
            // why, --json, --strict → stdout, stderr, exit code
            (Some("queued"), false, false, Said { stdout: None, stderr: None, code: 0 }),
            (Some("queued"), false, true, Said { stdout: None, stderr: None, code: 0 }),
            (Some("queued"), true, false, Said { stdout: out(true, "queued"), stderr: None, code: 0 }),
            (Some("queued"), true, true, Said { stdout: out(true, "queued"), stderr: None, code: 0 }),
            (Some("no_center"), false, false, Said { stdout: None, stderr: kept_no_center, code: 0 }),
            (Some("no_center"), false, true, Said { stdout: None, stderr: kept_no_center, code: NOT_SENT }),
            (Some("no_center"), true, false, Said { stdout: out(false, "no_center"), stderr: None, code: 0 }),
            (Some("no_center"), true, true, Said { stdout: out(false, "no_center"), stderr: kept_no_center, code: NOT_SENT }),
            (Some("too_old"), false, false, Said { stdout: None, stderr: kept_old, code: 0 }),
            (Some("too_old"), false, true, Said { stdout: None, stderr: kept_old, code: NOT_SENT }),
            (Some("too_old"), true, false, Said { stdout: out(false, "too_old"), stderr: None, code: 0 }),
            (Some("too_old"), true, true, Said { stdout: out(false, "too_old"), stderr: kept_old, code: NOT_SENT }),
            (None, false, false, Said { stdout: None, stderr: Some(NO_SERVICE), code: NOT_SENT }),
            (None, false, true, Said { stdout: None, stderr: Some(NO_SERVICE), code: NOT_SENT }),
            (None, true, false, Said { stdout: out(false, "no_service"), stderr: Some(NO_SERVICE), code: NOT_SENT }),
            (None, true, true, Said { stdout: out(false, "no_service"), stderr: Some(NO_SERVICE), code: NOT_SENT }),
        ];
        for (why, json, strict, want) in table {
            assert_eq!(said(why, &ids, json, strict), want, "{why:?} json={json} strict={strict}");
        }
    }

    /// `add --stdin` with nothing in it: nothing waits, so it is queued, exit 0.
    #[test]
    fn empty_stdin_is_nothing_to_do() {
        assert!(stdin_records("", None).unwrap().is_empty());
        assert!(stdin_records("\n  \n\t\n", Some("p")).unwrap().is_empty());
        assert_eq!(said(Some("queued"), &[], true, true), Said { stdout: Some(json!({"sink": true, "why": "queued", "ids": []})), stderr: None, code: 0 });
        assert_eq!(said(Some("queued"), &[], false, false), Said { stdout: None, stderr: None, code: 0 });
    }

    #[test]
    fn not_sent_is_the_not_running_code() {
        assert_eq!(NOT_SENT, crate::out::exit_code("not_running"));
    }

    #[test]
    fn add_asks_with_session_and_who() {
        let r = vec![rec(json!({"x":1}))];
        assert_eq!(add_cmd(&r, Some("term:pty:a"), Some("host"), None), json!({"cmd":"gather_add","records":[{"x":1}],"session":"term:pty:a","who":"host"}));
        assert_eq!(add_cmd(&r, None, None, None), json!({"cmd":"gather_add","records":[{"x":1}]}));
    }

    #[test]
    fn usage_lists_gather() {
        for v in ["add", "link", "move", "ls", "watch"] {
            assert!(crate::args::USAGE.contains(&format!("\nrapp gather {v} ")), "{v}");
        }
        assert!(crate::args::USAGE.contains("rapp gather add --stdin"));
        assert!(crate::args::USAGE.contains("--session"));
    }
}
