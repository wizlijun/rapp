//! Adapters (AI usage spec §7): what each CLI writes on this machine, read into events (time, session, subtask, and
//! with token usage the model and four kinds of tokens), task details (title, cwd) and quota readings. Only files the
//! CLIs write themselves are read; never their credentials.
//!
//! Files are read incrementally: `Seen` remembers, per file, how far it was read, which file it was (a new inode is a
//! new file), the time of the last event taken and what the parser needs to go on (Codex's running totals, Claude's
//! last message ids). A file read again from the start skips the events it already gave.

use super::price::Tokens;
use super::quota::Window;
use super::time;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Provider {
    Claude,
    Codex,
    Agy,
    Gemini,
}

pub const ALL: [Provider; 4] = [Provider::Claude, Provider::Codex, Provider::Agy, Provider::Gemini];

/// The CLIs the settings page lists without counting them yet (§7.5).
pub const LATER: &[(&str, &str)] = &[("opencode", "opencode"), ("dsh-tui", "DeepSeek Harness")];

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Agy => "agy",
            Provider::Gemini => "gemini",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
            Provider::Agy => "agy",
            Provider::Gemini => "Gemini CLI",
        }
    }

    pub fn of(id: &str) -> Option<Provider> {
        ALL.into_iter().find(|p| p.id() == id)
    }

    /// What it can give (§7.1). Claude's and agy's quota needs linking.
    pub fn caps(self) -> &'static [&'static str] {
        match self {
            Provider::Claude => &["quota", "usage", "activity", "model"],
            Provider::Codex => &["quota", "usage", "activity", "model", "plan"],
            Provider::Agy => &["quota", "usage", "activity", "model", "plan"],
            // Its quota is asked for with its sign-in, which rapp does not read.
            Provider::Gemini => &["usage", "activity", "model"],
        }
    }

    /// Whose quota comes through the status-bar relay (`ai_usage_link`).
    pub fn linkable(self) -> bool {
        matches!(self, Provider::Claude | Provider::Agy)
    }

    /// The executable's name.
    pub fn exe(self) -> &'static str {
        self.id()
    }
}

/// One thing an agent did.
#[derive(Clone, Debug, PartialEq)]
pub struct Ev {
    pub provider: Provider,
    pub session: String,
    pub at: i64,
    /// Part of a subtask (counted into its parent's task).
    pub sub: bool,
    /// The model and tokens, when the event carries usage.
    pub usage: Option<(String, Tokens)>,
    /// Part of a turn a timer started, at that time (work-time rules spec §3): it does not join other turns' work and
    /// counts only when the turn ran on long enough. None for a turn a person started.
    pub wake: Option<i64>,
}

/// What a session says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub title: Option<String>,
    pub cwd: Option<String>,
}

/// A quota reading from a session file (Codex).
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub at: i64,
    pub windows: Vec<Window>,
    pub plan: Option<String>,
}

/// What one pass over the files brought.
#[derive(Default)]
pub struct Batch {
    pub evs: Vec<Ev>,
    pub metas: Vec<(Provider, String, Meta)>,
    pub reading: Option<Reading>,
}

impl Batch {
    fn meta(&mut self, p: Provider, session: &str, m: Meta) {
        if m.title.is_some() || m.cwd.is_some() {
            self.metas.push((p, session.to_string(), m));
        }
    }
}

/// Where each file was left.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    /// Which file it was (inode, or creation time where there is none).
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub off: u64,
    /// The time of the last event taken from it.
    #[serde(default)]
    pub last_at: i64,
    #[serde(default)]
    pub mtime: i64,
    /// The parser's own state.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub x: Value,
}

fn file_id(m: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        m.ino()
    }
    #[cfg(not(unix))]
    {
        m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64)
    }
}

fn mtime(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// The most read from one file in one pass; the rest waits for the next.
const CHUNK: u64 = 8 << 20;

/// The new complete lines of `path` since `seen`, and whether earlier events must be skipped (the file was read
/// again from the start). `seen` moves past what is returned; a half-written last line waits.
fn new_lines(path: &Path, seen: &mut Seen) -> Option<(Vec<String>, Option<i64>)> {
    let meta = std::fs::metadata(path).ok()?;
    let (id, len, mt) = (file_id(&meta), meta.len(), mtime(&meta));
    let mut skip = None;
    if seen.id != id || len < seen.off {
        if seen.off > 0 || seen.last_at > 0 {
            skip = Some(seen.last_at);
        }
        *seen = Seen { id, off: 0, last_at: seen.last_at, mtime: 0, x: Value::Null };
    }
    seen.mtime = mt;
    if len == seen.off {
        return Some((vec![], skip));
    }
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(seen.off)).ok()?;
    let mut buf = Vec::new();
    f.take((len - seen.off).min(CHUNK)).read_to_end(&mut buf).ok()?;
    let end = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    seen.off += end as u64;
    let text = String::from_utf8_lossy(&buf[..end]);
    Some((text.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect(), skip))
}

/// Whether `s` is a CLI slash command (`/model`, `/resume`, `/settings`), not a path (`/Users/…`).
fn is_slash_cmd(s: &str) -> bool {
    let first = s.split_whitespace().next().unwrap_or("");
    first.starts_with('/') && first.len() > 1 && !first[1..].contains('/')
}

/// A title from a user's message: the first line, at most 80 characters; not a command wrapper or slash command.
fn title_of(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('<') || is_slash_cmd(s) {
        return None;
    }
    let line = s.lines().next().unwrap_or("").trim();
    let t: String = line.chars().take(80).collect();
    (!t.is_empty()).then_some(t)
}

/// The text of a message's `content`: a string, or the first text block.
fn text_of(content: &Value) -> Option<String> {
    match content {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => a.iter().find_map(|b| {
            let t = b["text"].as_str()?;
            (b["type"] == "text" || b["type"] == "input_text").then(|| t.to_string())
        }),
        _ => None,
    }
}

// ---- Claude Code (§7.2) ----

/// `<config>/projects/*/*.jsonl` and their subagents' `<config>/projects/*/<session>/subagents/*.jsonl`.
pub fn claude_files(config: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(projects) = std::fs::read_dir(config.join("projects")) else { return out };
    for p in projects.flatten() {
        let Ok(entries) = std::fs::read_dir(p.path()) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().is_some_and(|x| x == "jsonl") {
                out.push(path);
            } else if path.is_dir() {
                if let Ok(subs) = std::fs::read_dir(path.join("subagents")) {
                    out.extend(subs.flatten().map(|s| s.path()).filter(|s| s.extension().is_some_and(|x| x == "jsonl")));
                }
            }
        }
    }
    out
}

/// How many message keys a file remembers, to count a message written over several lines once.
const KEYS: usize = 32;

pub fn claude_scan(path: &Path, seen: &mut Seen, out: &mut Batch) {
    let Some((lines, skip)) = new_lines(path, seen) else { return };
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let mut keys: Vec<String> =
        seen.x["keys"].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut titled = seen.x["titled"] == true;
    let mut wake = seen.x["wake"].as_i64();
    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let session = v["sessionId"].as_str().map(String::from).unwrap_or_else(|| stem.clone());
        let sub = v["isSidechain"] == true;
        if v["type"] == "summary" {
            if let Some(t) = v["summary"].as_str().and_then(title_of) {
                out.meta(Provider::Claude, &session, Meta { title: Some(t), cwd: None });
                titled = true;
            }
            continue;
        }
        let Some(at) = time::parse(&v["timestamp"]) else { continue };
        let ty = v["type"].as_str().unwrap_or("");
        if ty != "assistant" && ty != "user" {
            continue;
        }
        // Who started the turn, followed through lines already taken too (a file read again starts with none).
        if ty == "user" {
            claude_turn(&v, at, &mut wake);
        }
        if skip.is_some_and(|s| at <= s) {
            continue;
        }
        let cwd = v["cwd"].as_str().map(String::from);
        if ty == "user" {
            let title = if titled || sub { None } else { text_of(&v["message"]["content"]).as_deref().and_then(title_of) };
            titled |= title.is_some();
            out.meta(Provider::Claude, &session, Meta { title, cwd });
            out.evs.push(Ev { provider: Provider::Claude, session, at, sub, usage: None, wake });
            seen.last_at = seen.last_at.max(at);
            continue;
        }
        let msg = &v["message"];
        let key = format!("{}:{}", msg["id"].as_str().unwrap_or(""), v["requestId"].as_str().unwrap_or(""));
        let usage = (!keys.contains(&key) && msg["usage"].is_object()).then(|| claude_usage(msg)).flatten();
        if usage.is_some() {
            keys.push(key);
            if keys.len() > KEYS {
                keys.remove(0);
            }
        }
        out.meta(Provider::Claude, &session, Meta { title: None, cwd });
        out.evs.push(Ev { provider: Provider::Claude, session, at, sub, usage, wake });
        seen.last_at = seen.last_at.max(at);
    }
    seen.x = json!({"keys": keys, "titled": titled, "wake": wake});
}

/// A Claude Code user line that starts a turn sets who started it (work-time rules spec §2–3): `turnOrigin` is on the
/// prompt line only. `scheduled` (/loop, CronCreate, ScheduleWakeup) is a timer; a background task coming back, a
/// usage limit resetting or a notice goes on with the turn before; anything else (a person, another session, the SDK,
/// the Host patrol's `巡检：`) is not a timer. Lines without `turnOrigin` (older versions, tool results, skill text)
/// change nothing unless their `origin` says a person.
fn claude_turn(v: &Value, at: i64, wake: &mut Option<i64>) {
    match v["turnOrigin"].as_str() {
        Some("scheduled") => *wake = Some(at),
        Some("task_notification" | "auto_continuation" | "system") => {}
        Some(_) => *wake = None,
        None if matches!(v["origin"]["kind"].as_str(), Some("human" | "peer")) => *wake = None,
        None => {}
    }
}

fn claude_usage(msg: &Value) -> Option<(String, Tokens)> {
    let u = &msg["usage"];
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let write = n("cache_creation_input_tokens");
    let write_1h = u["cache_creation"]["ephemeral_1h_input_tokens"].as_u64().unwrap_or(0).min(write);
    let t = Tokens { input: n("input_tokens"), cache_write: write, write_1h, cache_read: n("cache_read_input_tokens"), output: n("output_tokens") };
    let model = msg["model"].as_str().unwrap_or("").to_string();
    // Claude Code's own placeholder for a message it made up (an error, an interrupt) costs nothing.
    (!t.is_empty() && model != "<synthetic>").then_some((model, t))
}

// ---- Codex (§7.3) ----

/// `<codex home>/sessions/**/rollout-*.jsonl`.
pub fn codex_files(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(&home.join("sessions"), 4, &mut |p| {
        if p.extension().is_some_and(|x| x == "jsonl") && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rollout-")) {
            out.push(p.to_path_buf());
        }
    });
    out
}

fn walk(dir: &Path, depth: u32, f: &mut impl FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, f);
            }
        } else {
            f(&p);
        }
    }
}

/// The session id at the end of a rollout file's name (`rollout-<time>-<uuid>.jsonl`).
fn codex_session_of(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    if stem.len() >= 36 && stem.is_char_boundary(stem.len() - 36) {
        stem[stem.len() - 36..].to_string()
    } else {
        stem.to_string()
    }
}

pub fn codex_scan(path: &Path, seen: &mut Seen, out: &mut Batch) {
    let Some((lines, skip)) = new_lines(path, seen) else { return };
    let mut session = seen.x["session"].as_str().map(String::from).unwrap_or_else(|| codex_session_of(path));
    let mut model = seen.x["model"].as_str().unwrap_or("").to_string();
    let mut titled = seen.x["titled"] == true;
    let mut total: [u64; 4] = std::array::from_fn(|i| seen.x["total"][i].as_u64().unwrap_or(0));
    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let p = &v["payload"];
        let at = time::parse(&v["timestamp"]);
        let fresh = |at: i64| skip.is_none_or(|s| at > s);
        match (v["type"].as_str().unwrap_or(""), p["type"].as_str().unwrap_or("")) {
            ("session_meta", _) => {
                if let Some(id) = p["id"].as_str() {
                    session = id.to_string();
                }
                out.meta(Provider::Codex, &session, Meta { title: None, cwd: p["cwd"].as_str().map(String::from) });
            }
            ("turn_context", _) => {
                if let Some(m) = p["model"].as_str() {
                    model = m.to_string();
                }
                out.meta(Provider::Codex, &session, Meta { title: None, cwd: p["cwd"].as_str().map(String::from) });
            }
            ("event_msg", "token_count") => {
                let Some(at) = at else { continue };
                if let Some(r) = codex_reading(p, at) {
                    if out.reading.as_ref().is_none_or(|o| o.at <= r.at) {
                        out.reading = Some(r);
                    }
                }
                let u = &p["info"]["total_token_usage"];
                if !u.is_object() {
                    continue;
                }
                let now: [u64; 4] = ["input_tokens", "cached_input_tokens", "output_tokens", "reasoning_output_tokens"]
                    .map(|k| u[k].as_u64().unwrap_or(0));
                // A total that went down started over (a new run of the session): what it says now is new.
                let d: [u64; 4] = std::array::from_fn(|i| if now[i] >= total[i] { now[i] - total[i] } else { now[i] });
                total = now;
                let t = Tokens { input: d[0].saturating_sub(d[1]), cache_write: 0, write_1h: 0, cache_read: d[1], output: d[2] + d[3] };
                if fresh(at) && !t.is_empty() {
                    out.evs.push(Ev { provider: Provider::Codex, session: session.clone(), at, sub: false, usage: Some((model.clone(), t)), wake: None });
                    seen.last_at = seen.last_at.max(at);
                }
            }
            (ty, pty) => {
                let Some(at) = at else { continue };
                if !matches!(ty, "event_msg" | "response_item") || !fresh(at) {
                    continue;
                }
                let said = match (ty, pty) {
                    ("event_msg", "user_message") => p["message"].as_str().map(String::from),
                    ("response_item", "message") if p["role"] == "user" => text_of(&p["content"]),
                    _ => None,
                };
                if !titled {
                    if let Some(t) = said.as_deref().and_then(title_of) {
                        out.meta(Provider::Codex, &session, Meta { title: Some(t), cwd: None });
                        titled = true;
                    }
                }
                out.evs.push(Ev { provider: Provider::Codex, session: session.clone(), at, sub: false, usage: None, wake: None });
                seen.last_at = seen.last_at.max(at);
            }
        }
    }
    seen.x = json!({"session": session, "model": model, "titled": titled, "total": total});
}

/// `rate_limits` of a `token_count`: each window by its length (300 min = 5 h, 10080 = a week), and the plan.
fn codex_reading(p: &Value, at: i64) -> Option<Reading> {
    let rl = &p["rate_limits"];
    if !rl.is_object() {
        return None;
    }
    let mut windows = Vec::new();
    for key in ["primary", "secondary"] {
        let w = &rl[key];
        let Some(used) = w["used_percent"].as_f64() else { continue };
        let minutes = w["window_minutes"].as_u64().unwrap_or(0);
        let resets_at = time::parse(&w["resets_at"]).or_else(|| w["resets_in_seconds"].as_i64().map(|s| at + s));
        windows.push(Window::new(kind_of_minutes(minutes), None, used, resets_at, at));
    }
    let plan = rl["plan_type"].as_str().or(p["plan_type"].as_str()).and_then(codex_plan);
    (!windows.is_empty()).then_some(Reading { at, windows, plan })
}

pub fn kind_of_minutes(m: u64) -> String {
    match m {
        300 => "5h".into(),
        10080 => "week".into(),
        0 => "window".into(),
        m if m % 1440 == 0 => format!("{}d", m / 1440),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{m}m"),
    }
}

fn codex_plan(t: &str) -> Option<String> {
    let t = t.to_ascii_lowercase();
    Some(match t.as_str() {
        "plus" => "chatgpt-plus".into(),
        "pro" => "chatgpt-pro".into(),
        "team" | "business" => "chatgpt-business".into(),
        "enterprise" | "edu" => "chatgpt-enterprise".into(),
        "free" => "chatgpt-free".into(),
        "" => return None,
        other => format!("chatgpt-{other}"),
    })
}

// ---- agy (§7.4) ----

/// `<agy dir>/brain/<conversation-id>/.system_generated/logs/transcript.jsonl`.
pub fn agy_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(brains) = std::fs::read_dir(dir.join("brain")) else { return out };
    for b in brains.flatten() {
        let p = b.path().join(".system_generated").join("logs").join("transcript.jsonl");
        if p.is_file() {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn agy_has_transcript(dir: &Path, session: &str) -> bool {
    dir.join("brain").join(session).join(".system_generated").join("logs").join("transcript.jsonl").is_file()
}

/// The root parent conversation id when `session` is an agy subagent (`invoke_subagent`), from
/// `brain/<session>/.system_generated/messages/*.json`.
pub fn agy_parent(dir: &Path, session: &str) -> Option<String> {
    agy_parent_of(dir, session).flatten()
}

/// `agy_parent`, or None while `session` has no `messages` directory yet: not known, so not to be remembered (a
/// subagent's transcript may show up before its messages do).
fn agy_parent_of(dir: &Path, session: &str) -> Option<Option<String>> {
    let msgs = std::fs::read_dir(dir.join("brain").join(session).join(".system_generated").join("messages")).ok()?;
    for e in msgs.flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "json") || p.file_name().and_then(|n| n.to_str()) == Some("read.json") {
            continue;
        }
        let Ok(bytes) = std::fs::read(&p) else { continue };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else { continue };
        if let Some(root) = v["sourceMetadata"]["rootConversationId"].as_str().map(str::trim).filter(|r| !r.is_empty() && *r != session) {
            return Some(Some(root.to_string()));
        }
        if v["recipient"].as_str() == Some(session)
            && v["sourceMetadata"]["tool"]["toolCall"]["name"].as_str() == Some("invoke_subagent")
        {
            if let Some(sender) = v["sender"].as_str().map(str::trim).filter(|s| !s.is_empty() && *s != session) {
                return Some(Some(sender.to_string()));
            }
        }
    }
    Some(None)
}

/// Unwraps `<USER_REQUEST>…</USER_REQUEST>` in an agy `USER_INPUT` step so `title_of` can read what the user asked.
fn agy_user_text(s: &str) -> &str {
    if let Some((_, rest)) = s.split_once("<USER_REQUEST>") {
        return rest.split("</USER_REQUEST>").next().unwrap_or(rest).trim();
    }
    s.trim()
}

/// Fallback title from `annotations/<session>.pbtxt` (`title:"…"`), when the user's prompts were slash commands.
fn agy_annotation_title(dir: &Path, session: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("annotations").join(format!("{session}.pbtxt"))).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("title:").map(str::trim_start) {
            if rest.starts_with('"') {
                if let Ok(s) = serde_json::from_str::<String>(rest) {
                    if let Some(t) = title_of(&s) {
                        return Some(t);
                    }
                }
            }
        }
    }
    None
}

/// Scans one agy `transcript.jsonl`: each step's `created_at` builds the working timeline; `PLANNER_RESPONSE` and
/// `CHECKPOINT` (`/compact`) steps carry per-call `input_tokens` (uncached), `cache_read_tokens` (cached prefix) and
/// `output_tokens` (output + thinking). Subagents (`agy_parent`) fold into their root conversation with `sub = true`.
pub fn agy_scan(path: &Path, seen: &mut Seen, out: &mut Batch) {
    let prev_step = (seen.off > 0).then(|| seen.x["last_step"].as_i64()).flatten();
    let Some((lines, skip)) = new_lines(path, seen) else { return };
    let cid = path.ancestors().nth(3).and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("").to_string();
    if cid.is_empty() {
        return;
    }
    let data_dir = path.ancestors().nth(5);
    // `""`: a root conversation; None: not known yet (looked at again on the next lines).
    let parent: Option<String> = match seen.x.get("parent").and_then(Value::as_str) {
        Some(p) => Some(p.to_string()),
        None => data_dir.and_then(|d| agy_parent_of(d, &cid)).map(Option::unwrap_or_default),
    };
    let sub = parent.as_deref().is_some_and(|p| !p.is_empty());
    let session = match parent.as_deref() {
        Some(p) if sub => p.to_string(),
        _ => cid.clone(),
    };
    let mut model = seen.x["model"].as_str().unwrap_or("").to_string();
    let mut titled = seen.x["titled"] == true;
    let mut last_step = seen.x["last_step"].as_i64().or(prev_step);
    let mut check_prev = prev_step;
    let mut wake = seen.x["wake"].as_i64();
    let parsed: Vec<Value> = lines.into_iter().filter_map(|l| serde_json::from_str::<Value>(&l).ok()).collect();
    if model.is_empty() {
        if let Some(first_m) = parsed.iter().find_map(|v| v["model"].as_str().map(str::trim).filter(|m| !m.is_empty())) {
            model = first_m.to_string();
        }
    }
    for v in &parsed {
        let Some(at) = time::parse(&v["created_at"]).or_else(|| time::parse(&v["timestamp"])) else { continue };
        let step_idx = v["step_index"].as_i64();
        agy_turn(v, at, &mut wake);
        if let Some(s) = skip {
            if at > s {
                check_prev = None;
            } else if match (step_idx, check_prev) {
                (Some(idx), Some(ps)) => idx <= ps,
                _ => true,
            } {
                continue;
            }
        }
        if let Some(idx) = step_idx {
            last_step = Some(last_step.map_or(idx, |cur| cur.max(idx)));
        }
        if let Some(m) = v["model"].as_str().map(str::trim).filter(|m| !m.is_empty()) {
            model = m.to_string();
        }
        if !titled && !sub && v["type"] == "USER_INPUT" {
            if let Some(t) = v["content"].as_str().map(agy_user_text).and_then(title_of) {
                out.meta(Provider::Agy, &session, Meta { title: Some(t), cwd: None });
                titled = true;
            }
        }
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        let tok = Tokens {
            input: n("input_tokens"),
            cache_write: n("cache_write_tokens").max(n("cache_creation_input_tokens")),
            write_1h: 0,
            cache_read: n("cache_read_tokens").max(n("cache_read_input_tokens")),
            output: n("output_tokens"),
        };
        let usage = (!tok.is_empty()).then(|| {
            let m = if model.is_empty() { "unknown".to_string() } else { model.clone() };
            (m, tok)
        });
        out.evs.push(Ev { provider: Provider::Agy, session: session.clone(), at, sub, usage, wake });
        seen.last_at = seen.last_at.max(at);
    }
    if !titled && !sub {
        if let Some(t) = data_dir.and_then(|d| agy_annotation_title(d, &cid)) {
            out.meta(Provider::Agy, &session, Meta { title: Some(t), cwd: None });
            titled = true;
        }
    }
    seen.x = json!({"model": model, "titled": titled, "parent": parent, "last_step": last_step, "wake": wake});
}

/// An agy step that starts a turn sets who started it (work-time rules spec §2–3). `USER_INPUT` is a person (or the
/// Host patrol). A `SYSTEM_MESSAGE` carrying `[Message] … sender=… content=…` is a timer when it is what `schedule` sends
/// when due (from `<conversation>/task-N`) or the system's idle notice; the agent's own background command finishing or
/// still running, a subagent reporting back (from another conversation) and other system notices go on with the turn
/// before. Other steps change nothing.
fn agy_turn(v: &Value, at: i64, wake: &mut Option<i64>) {
    match v["type"].as_str() {
        Some("USER_INPUT") => *wake = None,
        Some("SYSTEM_MESSAGE") if agy_timed(v["content"].as_str().unwrap_or("")) => *wake = Some(at),
        _ => {}
    }
}

/// Whether an agy `SYSTEM_MESSAGE` is a timer's.
fn agy_timed(text: &str) -> bool {
    let body = text.split_once("<SYSTEM_MESSAGE>").map_or(text, |(_, b)| b);
    let Some((_, msg)) = body.split_once("[Message]") else { return false };
    let head = msg.lines().next().unwrap_or("");
    let Some(sender) = head.split_once("sender=").and_then(|(_, r)| r.split_whitespace().next()) else { return false };
    let content = msg.split_once("content=").map_or("", |(_, c)| c).trim_start();
    if sender == "system" {
        content.starts_with("[Notice] The conversation has been idle")
    } else {
        sender.contains("/task-") && !content.starts_with("Task id \"") && !content.starts_with("Background command is still running")
    }
}

/// First step timestamp of each root `brain/<cid>` transcript, for matching agy 1.5's `conversationId`-less history rows.
fn agy_brain_starts(dir: &Path) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    for p in agy_files(dir) {
        let Some(cid) = p.ancestors().nth(3).and_then(|x| x.file_name()).and_then(|s| s.to_str()) else { continue };
        if agy_parent(dir, cid).is_some() {
            continue;
        }
        let Ok(f) = std::fs::File::open(&p) else { continue };
        use std::io::BufRead;
        for line in std::io::BufReader::new(f).lines().map_while(Result::ok).take(4) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if let Some(at) = time::parse(&v["created_at"]).or_else(|| time::parse(&v["timestamp"])) {
                    out.push((cid.to_string(), at));
                    break;
                }
            }
        }
    }
    out
}

/// `history.jsonl`: each prompt with its time, workspace and conversation. Supplies `cwd` and `title`, while avoiding
/// duplicate `cwd@day` shadow tasks from agy 1.6's pre-ID echo lines, agy 1.5's ID-less initial lines, and slash commands.
pub fn agy_history(dir: &Path, seen: &mut Seen, out: &mut Batch) {
    let Some((lines, skip)) = new_lines(&dir.join("history.jsonl"), seen) else { return };
    let parsed: Vec<Value> = lines.into_iter().filter_map(|l| serde_json::from_str::<Value>(&l).ok()).collect();
    let has_brain = dir.join("brain").is_dir();
    let mut brain_starts: Option<Vec<(String, i64)>> = None;
    for (i, v) in parsed.iter().enumerate() {
        if v["type"] == "slash_command" {
            continue;
        }
        let Some(at) = time::parse(&v["timestamp"]) else { continue };
        if skip.is_some_and(|s| at <= s) {
            continue;
        }
        let display = v["display"].as_str().unwrap_or("");
        let slash = is_slash_cmd(display);
        let cwd = v["workspace"].as_str().map(String::from);
        let title = title_of(display);
        match v["conversationId"].as_str().filter(|c| !c.is_empty()) {
            Some(c) => {
                out.meta(Provider::Agy, c, Meta { title, cwd });
                if !slash && !agy_has_transcript(dir, c) {
                    out.evs.push(Ev { provider: Provider::Agy, session: c.to_string(), at, sub: false, usage: None, wake: None });
                }
                seen.last_at = seen.last_at.max(at);
            }
            None => {
                if slash {
                    continue;
                }
                // agy 1.6 writes the prompt once before `conversationId` is assigned and again right after with the id.
                let echoed = parsed[i + 1..].iter().take(4).any(|nxt| {
                    nxt["conversationId"].as_str().is_some_and(|c| !c.is_empty())
                        && nxt["workspace"] == v["workspace"]
                        && time::parse(&nxt["timestamp"]).is_some_and(|nt| (nt - at).abs() <= 5)
                });
                if echoed {
                    seen.last_at = seen.last_at.max(at);
                    continue;
                }
                if has_brain {
                    let starts = brain_starts.get_or_insert_with(|| agy_brain_starts(dir));
                    if let Some((cid, _)) = starts.iter().min_by_key(|(_, st)| (st - at).abs()).filter(|(_, st)| (st - at).abs() <= 5) {
                        out.meta(Provider::Agy, cid, Meta { title, cwd });
                    }
                    seen.last_at = seen.last_at.max(at);
                    continue;
                }
                let session = format!("{}@{}", cwd.as_deref().unwrap_or(""), time::day(at));
                out.meta(Provider::Agy, &session, Meta { title, cwd });
                out.evs.push(Ev { provider: Provider::Agy, session, at, sub: false, usage: None, wake: None });
                seen.last_at = seen.last_at.max(at);
            }
        }
    }
}

/// Legacy fallback for an agy conversation that has no `brain/<id>/.system_generated/logs/transcript.jsonl` (agy ≤ 1.5.21
/// without brain logs). Skips any conversation with a transcript or a parent subagent link, because SQLite `.db` mtimes
/// shift during idle WAL flushes and miss uncheckpointed WAL writes.
pub fn agy_conversations(dir: &Path, mtimes: &mut BTreeMap<String, i64>, out: &mut Batch) {
    let Ok(entries) = std::fs::read_dir(dir.join("conversations")) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if !p.extension().is_some_and(|x| x == "db") {
            continue;
        }
        let (Some(stem), Ok(meta)) = (p.file_stem().and_then(|s| s.to_str()), e.metadata()) else { continue };
        if agy_has_transcript(dir, stem) || agy_parent(dir, stem).is_some() {
            continue;
        }
        let mt = mtime(&meta);
        let was = mtimes.insert(stem.to_string(), mt);
        if was.is_some_and(|w| mt > w) {
            out.evs.push(Ev { provider: Provider::Agy, session: stem.to_string(), at: mt, sub: false, usage: None, wake: None });
        }
    }
}

// ---- Gemini CLI ----

/// `<tmp>/*/chats/session-*.jsonl` (`tmp` is `~/.gemini/tmp`, a directory for each project): a file for each session, as
/// Gemini CLI 0.74.1 writes them (`docs/superpowers/specs/2026-12-27-rapp-gemini-cli-design.md` §3.4).
pub fn gemini_files(tmp: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(projects) = std::fs::read_dir(tmp) else { return out };
    for p in projects.flatten() {
        let Ok(chats) = std::fs::read_dir(p.path().join("chats")) else { continue };
        let session = |f: &Path| f.extension().is_some_and(|x| x == "jsonl") && f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("session-"));
        out.extend(chats.flatten().map(|e| e.path()).filter(|f| session(f)));
    }
    out.sort();
    out
}

/// A Gemini CLI session file: a first line with its `sessionId`, then its messages (`type` `user` or `gemini`), a reply
/// written again when its tool calls are added, and `$set` lines between. A reply's `tokens` are counted once.
pub fn gemini_scan(path: &Path, seen: &mut Seen, out: &mut Batch) {
    let Some((lines, skip)) = new_lines(path, seen) else { return };
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let mut session = seen.x["session"].as_str().map_or(stem, String::from);
    let mut keys: Vec<String> =
        seen.x["keys"].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut titled = seen.x["titled"] == true;
    // The project's directory, in `.project_root` beside `chats/`.
    let root = path.parent().and_then(Path::parent).map(|d| d.join(".project_root"));
    let cwd = root.and_then(|r| std::fs::read_to_string(r).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(id) = v["sessionId"].as_str() {
            session = id.to_string();
            continue;
        }
        let ty = v["type"].as_str().unwrap_or("");
        if ty != "user" && ty != "gemini" {
            continue;
        }
        let Some(at) = time::parse(&v["timestamp"]) else { continue };
        if skip.is_some_and(|s| at <= s) {
            continue;
        }
        let mut usage = None;
        if ty == "user" {
            // Its first message is the context it gives the model (`<session_context>`), which is no title.
            let text = v["content"].as_array().and_then(|a| a.iter().find_map(|b| b["text"].as_str())).or(v["content"].as_str());
            let title = if titled { None } else { text.and_then(title_of) };
            titled |= title.is_some();
            out.meta(Provider::Gemini, &session, Meta { title, cwd: cwd.clone() });
        } else {
            let id = v["id"].as_str().unwrap_or("").to_string();
            usage = (!id.is_empty() && !keys.contains(&id)).then(|| gemini_usage(&v)).flatten();
            if usage.is_some() {
                keys.push(id);
                if keys.len() > KEYS {
                    keys.remove(0);
                }
            }
        }
        out.evs.push(Ev { provider: Provider::Gemini, session: session.clone(), at, sub: false, usage, wake: None });
        seen.last_at = seen.last_at.max(at);
    }
    seen.x = json!({"keys": keys, "titled": titled, "session": session});
}

/// A Gemini CLI reply's `tokens`: `input` holds what was read from the cache (`cached`) and leaves out its tools' prompt
/// (`tool`); `thoughts` are paid as output.
fn gemini_usage(v: &Value) -> Option<(String, Tokens)> {
    let t = &v["tokens"];
    if !t.is_object() {
        return None;
    }
    let n = |k: &str| t[k].as_u64().unwrap_or(0);
    let cached = n("cached").min(n("input"));
    let tokens = Tokens { input: n("input") - cached + n("tool"), cache_write: 0, write_1h: 0, cache_read: cached, output: n("output") + n("thoughts") };
    Some((v["model"].as_str().unwrap_or("").to_string(), tokens))
}

#[cfg(test)]
mod tests;
