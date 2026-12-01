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
}

pub const ALL: [Provider; 3] = [Provider::Claude, Provider::Codex, Provider::Agy];

/// The CLIs the settings page lists without counting them yet (§7.5).
pub const LATER: &[(&str, &str)] = &[("gemini", "Gemini CLI"), ("opencode", "opencode")];

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Agy => "agy",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
            Provider::Agy => "agy",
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
            Provider::Agy => &["quota", "activity"],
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

/// A title from a user's message: the first line, at most 80 characters; not a command wrapper.
fn title_of(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('<') {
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
        if skip.is_some_and(|s| at <= s) {
            continue;
        }
        let cwd = v["cwd"].as_str().map(String::from);
        if ty == "user" {
            let title = if titled || sub { None } else { text_of(&v["message"]["content"]).as_deref().and_then(title_of) };
            titled |= title.is_some();
            out.meta(Provider::Claude, &session, Meta { title, cwd });
            out.evs.push(Ev { provider: Provider::Claude, session, at, sub, usage: None });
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
        out.evs.push(Ev { provider: Provider::Claude, session, at, sub, usage });
        seen.last_at = seen.last_at.max(at);
    }
    seen.x = json!({"keys": keys, "titled": titled});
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
                    out.evs.push(Ev { provider: Provider::Codex, session: session.clone(), at, sub: false, usage: Some((model.clone(), t)) });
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
                out.evs.push(Ev { provider: Provider::Codex, session: session.clone(), at, sub: false, usage: None });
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

/// `history.jsonl`: each prompt with its time, workspace and conversation; the conversation is the task.
pub fn agy_history(dir: &Path, seen: &mut Seen, out: &mut Batch) {
    let Some((lines, skip)) = new_lines(&dir.join("history.jsonl"), seen) else { return };
    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(at) = time::parse(&v["timestamp"]) else { continue };
        if skip.is_some_and(|s| at <= s) {
            continue;
        }
        let cwd = v["workspace"].as_str().map(String::from);
        // A prompt before its conversation had an id: the workspace's prompts that day.
        let session = match v["conversationId"].as_str() {
            Some(c) => c.to_string(),
            None => format!("{}@{}", cwd.as_deref().unwrap_or(""), time::day(at)),
        };
        let title = v["display"].as_str().and_then(title_of);
        out.meta(Provider::Agy, &session, Meta { title, cwd });
        out.evs.push(Ev { provider: Provider::Agy, session, at, sub: false, usage: None });
        seen.last_at = seen.last_at.max(at);
    }
}

/// A conversation's database written since last seen: activity at that time (the conversation is still working).
pub fn agy_conversations(dir: &Path, mtimes: &mut BTreeMap<String, i64>, out: &mut Batch) {
    let Ok(entries) = std::fs::read_dir(dir.join("conversations")) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if !p.extension().is_some_and(|x| x == "db") {
            continue;
        }
        let (Some(stem), Ok(meta)) = (p.file_stem().and_then(|s| s.to_str()), e.metadata()) else { continue };
        let mt = mtime(&meta);
        let was = mtimes.insert(stem.to_string(), mt);
        if was.is_some_and(|w| mt > w) {
            out.evs.push(Ev { provider: Provider::Agy, session: stem.to_string(), at: mt, sub: false, usage: None });
        }
    }
}

#[cfg(test)]
mod tests;
