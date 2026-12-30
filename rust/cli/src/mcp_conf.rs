//! `rapp mcp install|uninstall|config` (install/check spec 2026-12-30 §6–§8, §10, §12): puts the `rapp` item into the
//! Claude desktop app's configuration, takes it out, or prints what to paste.
//!
//! The file is the owner's and holds other MCP servers, often with keys in their `env`. So only the top level and
//! `mcpServers` are laid out again (two spaces, a key a line, in their order); every other value is copied byte for byte
//! (R7.2, R7.3), by reading those two levels as ordered lists of keys and raw values: serde_json's `preserve_order` stays off
//! (R7.4). Nothing of the other items but their names and their number is ever said (P1).

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The file Claude reads, and the backup beside it (§16.3).
pub const FILE: &str = "claude_desktop_config.json";
pub const BACKUP: &str = "claude_desktop_config.json.rapp-backup";
/// The link the macOS pkg installs; the Windows install, which updates keep where it is (R6.5).
pub const MAC_LINK: &str = "/usr/local/bin/rapp";
pub const WIN_INSTALLED: &str = r"C:\Program Files\rapp\bin\rapp.exe";
/// The data directory settings Claude does not pass on (R6.6, F3).
const ENV_KEYS: [&str; 2] = ["RAPP_HOME", "RAPP_LOCAL"];

// ---------- the item ----------

/// The `rapp` item to write (§6.2): `args` is always `["mcp"]` (R6.7).
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub command: String,
    pub env: Vec<(String, String)>,
}

impl Want {
    /// This program's item (R6.5, R6.6); None when it cannot find itself (`M-NO-SELF`).
    pub fn here() -> Option<Want> {
        let command = self_command()?;
        let env = ENV_KEYS
            .iter()
            .filter_map(|k| {
                let v = std::env::var_os(k).filter(|v| !v.is_empty())?;
                let abs = std::path::absolute(&v).unwrap_or_else(|_| v.into());
                Some((k.to_string(), abs.display().to_string()))
            })
            .collect();
        Some(Want { command, env })
    }

    /// The item as JSON, for the checks.
    pub fn value(&self) -> Value {
        let mut v = json!({"command": self.command, "args": ["mcp"]});
        if !self.env.is_empty() {
            v["env"] = Value::Object(self.env.iter().map(|(k, v)| (k.clone(), json!(v))).collect());
        }
        v
    }
}

/// The program Claude should run on this system (R6.5).
pub fn self_command() -> Option<String> {
    if cfg!(target_os = "macos") && Path::new(MAC_LINK).exists() {
        return Some(MAC_LINK.into());
    }
    if cfg!(windows) && Path::new(WIN_INSTALLED).exists() {
        return Some(WIN_INSTALLED.into());
    }
    std::env::current_exe().ok().map(|p| p.display().to_string())
}

/// "一样" (§6.3): `item` is an object with this command, `["mcp"]` and every env key `want` writes at its value.
pub fn same(item: &Value, want: &Want) -> bool {
    item.is_object()
        && item["command"] == want.command.as_str()
        && item["args"] == json!(["mcp"])
        && want.env.iter().all(|(k, v)| item["env"][k] == v.as_str())
}

// ---------- the file, in order ----------

type Entries = Vec<(String, Box<RawValue>)>;

/// An object's keys and raw values in the order they are written, duplicates kept.
struct Ordered(Entries);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Entries;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Entries, A::Error> {
                let mut v = Vec::new();
                while let Some(e) = m.next_entry::<String, Box<RawValue>>()? {
                    v.push(e);
                }
                Ok(v)
            }
        }
        d.deserialize_map(V).map(Ordered)
    }
}

fn ordered(raw: &str) -> Option<Entries> {
    serde_json::from_str::<Ordered>(raw).ok().map(|o| o.0)
}

fn is_object(raw: &RawValue) -> bool {
    raw.get().trim_start().starts_with('{')
}

/// What is wrong with a file, so it is not written (§7.1 steps 4–5).
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Bad { line: usize, col: usize },
    NotObject,
    Dup(&'static str),
    ServersNotObject,
}

/// A configuration file read in order: its top level, and `mcpServers` when it has one.
pub struct Doc {
    top: Entries,
    servers: Option<Entries>,
}

const SERVERS: &str = "mcpServers";

impl Doc {
    /// Strict JSON (no comments, no trailing commas); a UTF-8 BOM is dropped and a blank file is `{}` (§7.1 steps 2–5).
    pub fn parse(bytes: &[u8]) -> Result<Doc, Shape> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let text = match std::str::from_utf8(bytes) {
            Ok(t) => t,
            Err(e) => return Err(Shape::Bad { line: 1 + bytes[..e.valid_up_to()].iter().filter(|b| **b == b'\n').count(), col: 1 }),
        };
        let text = if text.trim().is_empty() { "{}" } else { text };
        let raw: Box<RawValue> = serde_json::from_str(text).map_err(|e| Shape::Bad { line: e.line(), col: e.column() })?;
        if !is_object(&raw) {
            return Err(Shape::NotObject);
        }
        let top = ordered(raw.get()).ok_or(Shape::NotObject)?;
        let mut found = top.iter().filter(|(k, _)| k == SERVERS);
        let servers = match (found.next(), found.next()) {
            (Some(_), Some(_)) => return Err(Shape::Dup(SERVERS)),
            (None, _) => None,
            (Some((_, v)), None) if !is_object(v) => return Err(Shape::ServersNotObject),
            (Some((_, v)), None) => Some(ordered(v.get()).ok_or(Shape::ServersNotObject)?),
        };
        if servers.as_ref().is_some_and(|s| s.iter().filter(|(k, _)| k == "rapp").count() > 1) {
            return Err(Shape::Dup("rapp"));
        }
        Ok(Doc { top, servers })
    }

    /// The `rapp` item, as it is written.
    pub fn rapp(&self) -> Option<Value> {
        let raw = self.servers.as_ref()?.iter().find(|(k, _)| k == "rapp")?;
        serde_json::from_str(raw.1.get()).ok()
    }

    /// The names of the other items: all that may be said of them (P1).
    pub fn others(&self) -> Vec<String> {
        self.servers.iter().flatten().filter(|(k, _)| k != "rapp").map(|(k, _)| crate::say::plain(k)).collect()
    }

    /// The file with `mcpServers` set to `servers` (rendered values), everything else as it was.
    fn with_servers(&self, servers: &[(String, String)]) -> String {
        let block = object(servers, 1);
        let mut top: Vec<(String, String)> = Vec::new();
        let mut put = false;
        for (k, v) in &self.top {
            if k == SERVERS {
                top.push((k.clone(), block.clone()));
                put = true;
            } else {
                top.push((k.clone(), v.get().to_string()));
            }
        }
        if !put {
            top.push((SERVERS.into(), block));
        }
        object(&top, 0) + "\n"
    }

    fn servers_raw(&self) -> Vec<(String, String)> {
        self.servers.iter().flatten().map(|(k, v)| (k.clone(), v.get().to_string())).collect()
    }
}

/// An object of already-written values: a key a line, two spaces a level; `{}` when empty.
fn object(entries: &[(String, String)], depth: usize) -> String {
    if entries.is_empty() {
        return "{}".into();
    }
    let pad = "  ".repeat(depth + 1);
    let rows: Vec<String> = entries.iter().map(|(k, v)| format!("{pad}{}: {v}", Value::String(k.clone()))).collect();
    format!("{{\n{}\n{}}}", rows.join(",\n"), "  ".repeat(depth))
}

/// The `rapp` item written new, at `depth` (§6.2).
fn item_text(want: &Want, depth: usize) -> String {
    let mut rows = vec![("command".to_string(), Value::String(want.command.clone()).to_string()), ("args".into(), r#"["mcp"]"#.into())];
    if !want.env.is_empty() {
        rows.push(("env".into(), env_text(&[], want, depth + 1)));
    }
    object(&rows, depth)
}

/// `env` with `want`'s keys set and the others (`had`) left as written.
fn env_text(had: &[(String, Box<RawValue>)], want: &Want, depth: usize) -> String {
    let mut rows: Vec<(String, String)> = had.iter().map(|(k, v)| (k.clone(), v.get().to_string())).collect();
    for (k, v) in &want.env {
        let text = Value::String(v.clone()).to_string();
        match rows.iter_mut().find(|(rk, _)| rk == k) {
            Some(r) => r.1 = text,
            None => rows.push((k.clone(), text)),
        }
    }
    object(&rows, depth)
}

/// The item `raw` (an object) put right: command, args and the env keys set, its other keys and env keys left as written.
fn fixed_text(raw: &str, want: &Want, depth: usize) -> String {
    let had = ordered(raw).unwrap_or_default();
    let mut rows: Vec<(String, String)> = Vec::new();
    let (mut command, mut args, mut env) = (false, false, false);
    for (k, v) in &had {
        let text = match k.as_str() {
            "command" => {
                command = true;
                Value::String(want.command.clone()).to_string()
            }
            "args" => {
                args = true;
                r#"["mcp"]"#.into()
            }
            "env" if !want.env.is_empty() => {
                env = true;
                let inner = if is_object(v) { ordered(v.get()).unwrap_or_default() } else { Vec::new() };
                env_text(&inner, want, depth + 1)
            }
            _ => v.get().to_string(),
        };
        rows.push((k.clone(), text));
    }
    if !command {
        rows.push(("command".into(), Value::String(want.command.clone()).to_string()));
    }
    if !args {
        rows.push(("args".into(), r#"["mcp"]"#.into()));
    }
    if !env && !want.env.is_empty() {
        rows.push(("env".into(), env_text(&[], want, depth + 1)));
    }
    object(&rows, depth)
}

/// What install or uninstall does to one file (§7.1 step 6, §8).
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Add,
    /// `old`: the command it had; `item`: whether it was an object at all.
    Fix { old: Option<String>, item: bool },
    Same,
    Remove,
    NotThere,
}

/// Install's change to `doc`, and the new file when there is one.
pub fn plan_install(doc: &Doc, want: &Want) -> (Change, Option<String>) {
    let Some(servers) = &doc.servers else {
        return (Change::Add, Some(doc.with_servers(&[("rapp".into(), item_text(want, 2))])));
    };
    let Some((_, raw)) = servers.iter().find(|(k, _)| k == "rapp") else {
        let mut rows = doc.servers_raw();
        rows.push(("rapp".into(), item_text(want, 2)));
        return (Change::Add, Some(doc.with_servers(&rows)));
    };
    let item: Value = serde_json::from_str(raw.get()).unwrap_or(Value::Null);
    if same(&item, want) {
        return (Change::Same, None);
    }
    let change = Change::Fix { old: item["command"].as_str().map(String::from), item: item.is_object() };
    let text = if is_object(raw) { fixed_text(raw.get(), want, 2) } else { item_text(want, 2) };
    let rows: Vec<(String, String)> = doc.servers_raw().into_iter().map(|(k, v)| if k == "rapp" { (k, text.clone()) } else { (k, v) }).collect();
    (change, Some(doc.with_servers(&rows)))
}

/// Uninstall's change: the `rapp` item gone, an empty `mcpServers` kept (R8.1).
pub fn plan_uninstall(doc: &Doc) -> (Change, Option<String>) {
    if doc.rapp().is_none() && !doc.servers.iter().flatten().any(|(k, _)| k == "rapp") {
        return (Change::NotThere, None);
    }
    let rows: Vec<(String, String)> = doc.servers_raw().into_iter().filter(|(k, _)| k != "rapp").collect();
    (Change::Remove, Some(doc.with_servers(&rows)))
}

// ---------- where ----------

/// Where to look: the system and the directories it gives.
#[derive(Clone, Debug)]
pub struct Env {
    pub os: &'static str,
    pub home: Option<PathBuf>,
    pub appdata: Option<PathBuf>,
    pub localappdata: Option<PathBuf>,
}

impl Env {
    pub fn here() -> Env {
        let abs = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
        Env { os: std::env::consts::OS, home: rapp_net::config::user_home(), appdata: abs("APPDATA"), localappdata: abs("LOCALAPPDATA") }
    }

    /// The Claude directories of the store/website install (`Packages\Claude_*\LocalCache\Roaming\Claude`), in name order.
    fn packaged(&self) -> Vec<PathBuf> {
        let Some(local) = &self.localappdata else { return Vec::new() };
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(local.join("Packages"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("Claude_"))
            .map(|e| e.path().join("LocalCache").join("Roaming").join("Claude"))
            .collect();
        dirs.sort();
        dirs
    }

    /// The files Claude may read, in order (§6.1).
    pub fn candidates(&self) -> Vec<PathBuf> {
        match self.os {
            "macos" => self.home.iter().map(|h| h.join("Library").join("Application Support").join("Claude").join(FILE)).collect(),
            "windows" => {
                let mut v: Vec<PathBuf> = self.packaged().into_iter().map(|d| d.join(FILE)).collect();
                v.extend(self.appdata.iter().map(|a| a.join("Claude").join(FILE)));
                v
            }
            _ => Vec::new(),
        }
    }

    /// The candidates whose directory is there (§6.1, R6.1).
    pub fn targets(&self) -> Vec<PathBuf> {
        self.candidates().into_iter().filter(|p| p.parent().is_some_and(Path::is_dir)).collect()
    }

    /// The directories of Claude's logs, in order (§9.6).
    pub fn log_dirs(&self) -> Vec<PathBuf> {
        match self.os {
            "macos" => self.home.iter().map(|h| h.join("Library").join("Logs").join("Claude")).collect(),
            "windows" => {
                let mut v: Vec<PathBuf> = self.packaged().into_iter().map(|d| d.join("logs")).collect();
                v.extend(self.appdata.iter().map(|a| a.join("Claude").join("logs")));
                v.extend(self.localappdata.iter().map(|a| a.join("Claude").join("logs")));
                v
            }
            _ => Vec::new(),
        }
    }
}

/// `p` as a person reads it: the home as `~` (not on Windows, R5.4).
pub fn tilde(p: &Path, home: Option<&Path>) -> String {
    if !cfg!(windows) {
        if let Some(rest) = home.and_then(|h| p.strip_prefix(h).ok()) {
            return if rest.as_os_str().is_empty() { "~".into() } else { format!("~/{}", rest.display()) };
        }
    }
    p.display().to_string()
}

/// A path string as a person reads it.
pub fn tilde_str(p: &str, home: Option<&Path>) -> String {
    tilde(Path::new(p), home)
}

// ---------- the words (§12) ----------

pub fn m_no_claude(dir: &str) -> String {
    format!("没找到 Claude 桌面版（{dir} 不在）。先装 Claude 桌面版并打开一次。")
}
pub const M_NO_SELF: &str = "找不到 rapp 自己装在哪。重新安装 rApp 再试。";
pub const M_OWNER_ONLY: &str = "这件事只能你自己在终端里做：它往你的 Claude 应用里装东西，Host 和它开的程序不能碰";
pub const M_DRY: &str = "只是看看，什么都没改。";
const M_BACKUP: &str = "改之前的样子存成了同目录的 claude_desktop_config.json.rapp-backup";
const M_VERIFY_FAIL: &str = "写进去以后对不上，已经换回原来的样子。把这一行交给项目经理。";

fn m_others(names: &[String]) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let mut shown = names.iter().take(5).cloned().collect::<Vec<_>>().join("、");
    if names.len() > 5 {
        shown += "等";
    }
    Some(format!("里面原有的 {} 项（{shown}）不动。", names.len()))
}

/// The words for a shape that is not written.
pub fn m_shape(shape: &Shape, path: &str) -> String {
    match shape {
        Shape::Bad { line, col } => format!("{path} 第 {line} 行第 {col} 列不是合法的 JSON，没有改。先把它改对，再运行 rapp mcp install。"),
        Shape::NotObject => format!("{path} 最外层不是一组设置（应该以 {{ 开头），没有改。"),
        Shape::Dup(k) => format!("{path} 里有两个 {k}，没有改。留一个，再运行 rapp mcp install。"),
        Shape::ServersNotObject => format!("{path} 里的 mcpServers 不是一组设置，没有改。"),
    }
}

/// M-RESTART-* (§7.3) for what is known of Claude.
pub fn m_restart(claude: &crate::mcp_proc::Claude) -> &'static str {
    use crate::mcp_proc::Claude;
    match claude {
        Claude::Running(_) if cfg!(windows) => "Claude 正开着：在托盘的 Claude 图标上点右键选“退出”，再打开。只关窗口不算，它只在启动时读这个文件。",
        Claude::Running(_) => "Claude 正开着：按 ⌘Q 完全退出，再打开。只关窗口不算，它只在启动时读这个文件。",
        Claude::NotRunning => "Claude 没开着。下次打开就生效。",
        Claude::Unknown => "Claude 开着的话：完全退出，再打开。它只在启动时读这个文件。",
    }
}

/// M-QUIT.
pub fn m_quit() -> &'static str {
    if cfg!(windows) {
        "在托盘的 Claude 图标上点右键选“退出”，再打开"
    } else {
        "按 ⌘Q 完全退出 Claude，再打开"
    }
}

// ---------- doing it ----------

/// What was said, in order: (to stderr, the line).
#[derive(Debug, Default)]
pub struct Said {
    pub lines: Vec<(bool, String)>,
}

impl Said {
    fn out(&mut self, l: impl Into<String>) {
        self.lines.push((false, l.into()));
    }
    fn err(&mut self, l: impl Into<String>) {
        self.lines.push((true, l.into()));
    }
    #[cfg(test)]
    pub fn text(&self) -> String {
        self.lines.iter().map(|(_, l)| format!("{l}\n")).collect()
    }
    fn print(&self) {
        for (err, l) in &self.lines {
            if *err {
                eprintln!("{l}");
            } else {
                println!("{l}");
            }
        }
    }
}

/// How it went over all the targets.
#[derive(Debug, Default, PartialEq)]
pub struct Done {
    /// Some target was written (M-ADD, M-FIX, M-REMOVE).
    pub changed: bool,
    /// Some target was not done.
    pub failed: bool,
    /// Every target was M-SAME.
    pub all_same: bool,
}

/// A file's modification time and length, or None when it is not there.
pub type Stamp = Option<(SystemTime, u64)>;

fn stamp(p: &Path) -> Stamp {
    std::fs::metadata(p).ok().map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}

/// The file changed between reading it and putting the new one in place (§7.1 step 11, T15).
pub fn raced(before: Stamp, now: Stamp) -> bool {
    before != now
}

#[cfg(unix)]
fn mode_of(m: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o7777
}
#[cfg(not(unix))]
fn mode_of(_: &std::fs::Metadata) -> u32 {
    0o600
}

/// Writes `bytes` to `p` with `mode` on Unix; `new`: it must not be there yet. Synced to disk.
fn write_with(p: &Path, bytes: &[u8], mode: u32, new: bool) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true);
    if new {
        o.create_new(true);
    } else {
        o.create(true).truncate(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(mode);
    }
    let mut f = o.open(p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Install (`want` Some) or uninstall over every target (§7.1, §8); a target not done does not stop the others (R6.2).
/// `home` is for showing paths. The words of each target are said; the closing ones are [`closing`]'s.
pub fn apply(targets: &[PathBuf], want: Option<&Want>, dry: bool, home: Option<&Path>) -> (Said, Done) {
    let mut said = Said::default();
    let mut done = Done { all_same: !targets.is_empty(), ..Default::default() };
    for target in targets {
        let r = one(target, want, dry, home, &mut said);
        done.changed |= matches!(r, Some(Change::Add | Change::Fix { .. } | Change::Remove));
        done.failed |= r.is_none();
        done.all_same &= r == Some(Change::Same);
    }
    (said, done)
}

/// One target: what was done to it (or would be, with `dry`); None when it was not done.
fn one(target: &Path, want: Option<&Want>, dry: bool, home: Option<&Path>, said: &mut Said) -> Option<Change> {
    let shown = tilde(target, home);
    // A link is followed: the file it points to is the one changed (R6.3).
    let real = match std::fs::symlink_metadata(target) {
        Ok(m) if m.file_type().is_symlink() => match std::fs::canonicalize(target) {
            Ok(r) => r,
            Err(e) => {
                said.out(format!("要改的文件：{shown}"));
                said.err(format!("读不了 {shown}：{e}"));
                return None;
            }
        },
        _ => target.to_path_buf(),
    };
    said.out(format!("要改的文件：{shown}"));
    // 1. Read.
    let (bytes, before, mode) = match std::fs::read(&real) {
        Ok(b) => {
            let m = std::fs::metadata(&real).ok();
            (Some(b), stamp(&real), m.as_ref().map_or(0o600, mode_of))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, None, 0o600),
        Err(e) => {
            said.err(format!("读不了 {shown}：{e}"));
            return None;
        }
    };
    // 2–5. Parse and look at the shape.
    let doc = match Doc::parse(bytes.as_deref().unwrap_or(b"{}")) {
        Ok(d) => d,
        Err(s) => {
            said.err(m_shape(&s, &shown));
            return None;
        }
    };
    // 6. The new content.
    let (change, new) = match want {
        Some(w) => plan_install(&doc, w),
        None => plan_uninstall(&doc),
    };
    if let (Change::Add | Change::Fix { .. }, Some(w)) = (&change, want) {
        for (k, v) in &w.env {
            said.out(format!("Claude 起 rapp 时不带这个终端里的设置，所以把 {k}={} 也写进去。", tilde_str(v, home)));
        }
    }
    let cmd = want.map(|w| tilde_str(&w.command, home)).unwrap_or_default();
    match &change {
        Change::Add => said.out(format!("加一项 rapp：{cmd} mcp")),
        Change::Fix { old, item } => {
            let old = match (old, item) {
                (_, false) => "（不是一项设置）".to_string(),
                (Some(o), true) => tilde_str(&crate::say::plain(o), home),
                (None, true) => "（没写程序）".to_string(),
            };
            said.out(format!("把 rapp 这一项改对：{old} → {cmd} mcp"));
        }
        Change::Same => said.out(format!("已经装好了：{shown} 里有 rapp，指向 {cmd}。")),
        Change::Remove => said.out("拿掉 rapp 这一项。"),
        Change::NotThere => said.out(format!("本来就没装：{shown} 里没有 rapp。")),
    }
    if let Some(o) = m_others(&doc.others()) {
        said.out(o);
    }
    // 7. Nothing to change; 8. only looking.
    let Some(new) = new else { return Some(change) };
    if dry {
        return Some(change);
    }
    let dir = real.parent().unwrap_or(Path::new("."));
    // 9. The backup.
    if let Some(b) = &bytes {
        let backup = dir.join(BACKUP);
        if let Err(e) = write_with(&backup, b, mode, false) {
            said.err(format!("备份写不进 {}：{e}。没有改。", tilde(&backup, home)));
            return None;
        }
        said.out(M_BACKUP);
    }
    // 10–12. A temporary file, looked at once more, put in place.
    let tmp = dir.join(format!(".{FILE}.rapp-{}.tmp", std::process::id()));
    let fail = |said: &mut Said, e: String| {
        let _ = std::fs::remove_file(&tmp);
        said.err(e);
        None
    };
    if let Err(e) = write_with(&tmp, new.as_bytes(), mode, true) {
        return fail(said, format!("写不进 {shown}：{e}。原来的文件没动。"));
    }
    if raced(before, stamp(&real)) {
        return fail(said, format!("{shown} 刚被别的程序改了，没有改。再运行一次 rapp mcp install。"));
    }
    if let Err(e) = std::fs::rename(&tmp, &real) {
        return fail(said, format!("写不进 {shown}：{e}。原来的文件没动。"));
    }
    // 13. Read back.
    let back = std::fs::read(&real).ok().and_then(|b| Doc::parse(&b).ok());
    let right = match (back, want) {
        (Some(d), Some(w)) => d.rapp().is_some_and(|r| same(&r, w)),
        (Some(d), None) => d.rapp().is_none(),
        (None, _) => false,
    };
    if !right {
        match &bytes {
            Some(b) => {
                let _ = write_with(&real, b, mode, false);
            }
            None => {
                let _ = std::fs::remove_file(&real);
            }
        }
        said.err(M_VERIFY_FAIL);
        return None;
    }
    said.out("");
    said.out(match change {
        Change::Add => "加好了。",
        Change::Remove => "拿掉了。",
        _ => "改好了。",
    });
    Some(change)
}

/// The closing words once every target is done (§7.3, R8.3).
pub fn closing(install: bool, dry: bool, done: &Done, claude: impl FnOnce() -> crate::mcp_proc::Claude) -> Vec<String> {
    if dry {
        return vec![M_DRY.into()];
    }
    let mut v = Vec::new();
    if done.changed {
        v.push(m_restart(&claude()).to_string());
        if install {
            v.push("重开以后运行 rapp mcp check。".into());
        }
    } else if install && done.all_same {
        v.push("运行 rapp mcp check 看通没通。".into());
    }
    v
}

/// Only the owner's own terminal (R6.9): a readable, non-empty `owner.token` in `local`; it is read, never sent or shown.
pub fn owner_gate(local: &Path) -> Result<(), &'static str> {
    match crate::ipc::with_owner_in(json!({}), local) {
        Ok(_) => Ok(()),
        Err(e) if e == crate::ipc::OWNER_OLD_SERVICE => Err(crate::ipc::OWNER_OLD_SERVICE),
        Err(_) => Err(M_OWNER_ONLY),
    }
}

/// `rapp mcp install` (`install`) or `uninstall`: the exit code.
pub async fn run(install: bool, dry: bool) -> i32 {
    // In a card marked 外部风险 this ends with 6 before anything (R6.8).
    crate::ipc::risk_check().await;
    if let Err(line) = owner_gate(&crate::ipc::local_dir()) {
        eprintln!("{line}");
        return 1;
    }
    let env = Env::here();
    let home = env.home.as_deref();
    let targets = env.targets();
    let want = match install {
        true => match Want::here() {
            Some(w) => Some(w),
            None => {
                eprintln!("{M_NO_SELF}");
                return 1;
            }
        },
        false => None,
    };
    if targets.is_empty() {
        let first = env.candidates().into_iter().next();
        if !install {
            // Nothing to take out (R8.2).
            let shown = first.as_deref().map(|p| tilde(p, home)).unwrap_or_else(|| "Claude 的配置".into());
            println!("本来就没装：{shown} 里没有 rapp。");
            return 0;
        }
        let dir = first.as_deref().and_then(Path::parent).map(|d| tilde(d, home)).unwrap_or_else(|| "Claude 的配置目录".into());
        eprintln!("{}", m_no_claude(&dir));
        return 1;
    }
    let (said, done) = apply(&targets, want.as_ref(), dry, home);
    said.print();
    for l in closing(install, dry, &done, crate::mcp_proc::claude) {
        println!("{l}");
    }
    i32::from(done.failed)
}

// ---------- rapp mcp config ----------

/// Claude Code's own command that adds rapp for every project of this account (linux-parity #12): the name before the
/// variadic `--env`, each word quoted for a shell when it needs it.
fn claude_code_line(here: &str, env: &[(String, String)]) -> String {
    let q = |s: &str| {
        if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-=:+,@%".contains(&b)) {
            s.to_string()
        } else {
            format!("'{}'", s.replace('\'', r"'\''"))
        }
    };
    let mut line = "claude mcp add --scope user rapp".to_string();
    for (k, v) in env {
        line.push_str(&format!(" --env {}", q(&format!("{k}={v}"))));
    }
    line.push_str(&format!(" -- {} mcp", q(here)));
    line
}

/// `rapp mcp config [--all]` on this system (§10).
pub fn config_here(all: bool) -> String {
    let home = rapp_net::config::user_home();
    let exe = std::env::current_exe().map(|p| tilde(&p, home.as_deref())).unwrap_or_else(|_| "rapp".into());
    let env = Want::here().map(|w| w.env).unwrap_or_default();
    let mac = if cfg!(target_os = "macos") { self_command().unwrap_or_else(|| MAC_LINK.into()) } else { MAC_LINK.into() };
    let win = if cfg!(windows) { self_command().unwrap_or_else(|| WIN_INSTALLED.into()) } else { WIN_INSTALLED.into() };
    let here = self_command().unwrap_or_else(|| "rapp".into());
    config_text(std::env::consts::OS, all, &mac, &win, &env, &exe, &here)
}

/// What `rapp mcp config` prints: this system's piece, or both (`all`, or a system Claude is not on) (R10.2–R10.5).
/// On Linux, where there is no Claude app, Claude Code's line with `here` (this computer's rapp) comes first.
pub fn config_text(os: &str, all: bool, mac: &str, win: &str, env: &[(String, String)], exe: &str, here: &str) -> String {
    let both = all || !matches!(os, "macos" | "windows");
    let mut out = vec![format!("rapp {}，{exe}", env!("CARGO_PKG_VERSION")), String::new()];
    if os == "linux" {
        out.push("这台是 Linux，没有 Claude 应用。用 Claude Code 的话，运行这一行：".into());
        out.push(claude_code_line(here, env));
        out.push("下面两段是给 Mac 和 Windows 上的 Claude 应用的。".into());
        out.push(String::new());
    }
    let piece = |out: &mut Vec<String>, wherever: &str, win_note: bool, command: &str| {
        let want = Want { command: command.into(), env: env.to_vec() };
        out.push(format!("把下面这段加进 Claude 应用的配置文件：{wherever}"));
        if win_note {
            out.push("从官网或商店装的 Claude 读的是第一处；两处都有就两处都加。".into());
        }
        out.push(object(&[(SERVERS.into(), object(&[("rapp".into(), item_text(&want, 2))], 1))], 0));
        out.push("文件里已经有 \"mcpServers\" 的，只把其中的 \"rapp\" 一项加进去，别的不动。".into());
        out.push("改完要完全退出 Claude 再打开，它只在启动时读这个文件。".into());
        out.push(String::new());
    };
    if both || os == "macos" {
        piece(&mut out, "~/Library/Application Support/Claude/claude_desktop_config.json", false, mac);
    }
    if both || os == "windows" {
        piece(
            &mut out,
            r"%LOCALAPPDATA%\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Roaming\Claude\claude_desktop_config.json 和 %APPDATA%\Claude\claude_desktop_config.json",
            true,
            win,
        );
    }
    out.push("不想手工改：rapp mcp install".into());
    out.push("装好后：rapp mcp check".into());
    out.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want() -> Want {
        Want { command: "/usr/local/bin/rapp".into(), env: Vec::new() }
    }

    fn install(text: &str, w: &Want) -> (Change, Option<String>) {
        plan_install(&Doc::parse(text.as_bytes()).unwrap(), w)
    }

    /// The written file: strict JSON, no BOM, LF ends, exactly one at the end, and rapp is "一样" (R7.1).
    fn good(text: &str, w: &Want) -> Value {
        assert!(!text.starts_with('\u{feff}') && text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
        let v: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
        assert!(same(&v["mcpServers"]["rapp"], w), "{text}");
        v
    }

    const NOTEMD: &str = r#"{
    "command": "/opt/notemd/bin/notemd-mcp",
    "args": ["serve",   "--stdio"],
    "env": {"NOTEMD_TOKEN": "sk-secret-123", "Z": 1, "A": 2}
  }"#;

    /// T4: added at the end; the other item byte for byte, the key order kept; only its name is said.
    #[test]
    fn added_beside_another_item_untouched() {
        let text = format!("{{\n  \"globalShortcut\": \"\",\n  \"mcpServers\": {{\n    \"notemd\": {NOTEMD}\n  }},\n  \"z\": true\n}}\n");
        let doc = Doc::parse(text.as_bytes()).unwrap();
        assert_eq!(doc.others(), ["notemd"]);
        let (c, new) = plan_install(&doc, &want());
        assert_eq!(c, Change::Add);
        let new = new.unwrap();
        good(&new, &want());
        assert!(new.contains(NOTEMD), "{new}");
        let keys: Vec<String> = ordered(&new).unwrap().into_iter().map(|e| e.0).collect();
        assert_eq!(keys, ["globalShortcut", "mcpServers", "z"]);
        let top = ordered(&new).unwrap();
        let servers = ordered(top[1].1.get()).unwrap();
        assert_eq!(servers.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["notemd", "rapp"]);
    }

    /// No mcpServers: put at the end of the top level, with only rapp.
    #[test]
    fn no_servers_yet() {
        let (c, new) = install("{\"a\": [1, 2]}", &want());
        assert_eq!(c, Change::Add);
        let new = new.unwrap();
        assert_eq!(new, "{\n  \"a\": [1, 2],\n  \"mcpServers\": {\n    \"rapp\": {\n      \"command\": \"/usr/local/bin/rapp\",\n      \"args\": [\"mcp\"]\n    }\n  }\n}\n");
        good(&new, &want());
        // Blank is {} (§7.1 step 3).
        for blank in ["", "  \n\t"] {
            assert_eq!(install(blank, &want()).0, Change::Add);
        }
    }

    /// T5: numbers, escapes, nested key order and spacing elsewhere are copied as written.
    #[test]
    fn other_values_are_copied_byte_for_byte() {
        let pieces = ["12345678901234567890", "1.0", r#""\u00e9""#, r#"{"z": 1, "a": {"y": 2,   "b": 3}}"#, "[ 1 ,2 ]"];
        let text = format!(
            "{{\"n\": {}, \"f\": {}, \"s\": {}, \"o\": {}, \"mcpServers\": {{\"x\": {}}}}}",
            pieces[0], pieces[1], pieces[2], pieces[3], pieces[4]
        );
        let new = install(&text, &want()).1.unwrap();
        good(&new, &want());
        for p in pieces {
            assert!(new.contains(p), "{p} in {new}");
        }
    }

    /// T7: the command put right; the item's other keys and env keys stay.
    #[test]
    fn an_old_item_is_put_right() {
        let w = Want { command: "/usr/local/bin/rapp".into(), env: vec![("RAPP_HOME".into(), "/data/rapp".into())] };
        let text = r#"{"mcpServers": {"rapp": {"command": "/old/rapp", "x": 1, "env": {"KEEP": "k", "RAPP_HOME": "/old"}}}}"#;
        let (c, new) = install(text, &w);
        assert_eq!(c, Change::Fix { old: Some("/old/rapp".into()), item: true });
        let v = good(&new.unwrap(), &w);
        assert_eq!(v["mcpServers"]["rapp"], json!({"command": "/usr/local/bin/rapp", "x": 1, "args": ["mcp"], "env": {"KEEP": "k", "RAPP_HOME": "/data/rapp"}}));
        // env not an object: replaced by R6.6's.
        let v = good(&install(r#"{"mcpServers": {"rapp": {"command": "/old", "env": 5}}}"#, &w).1.unwrap(), &w);
        assert_eq!(v["mcpServers"]["rapp"]["env"], json!({"RAPP_HOME": "/data/rapp"}));
    }

    /// T8: not an object: replaced whole.
    #[test]
    fn a_string_item_is_replaced() {
        let (c, new) = install(r#"{"mcpServers": {"rapp": "rapp mcp", "b": {}}}"#, &want());
        assert_eq!(c, Change::Fix { old: None, item: false });
        let v = good(&new.unwrap(), &want());
        assert_eq!(v["mcpServers"]["rapp"], json!({"command": "/usr/local/bin/rapp", "args": ["mcp"]}));
        assert_eq!(v["mcpServers"]["b"], json!({}));
    }

    /// T6 (pure part): the same item is not written.
    #[test]
    fn the_same_is_left_alone() {
        let text = r#"{"mcpServers": {"rapp": {"command": "/usr/local/bin/rapp", "args": ["mcp"], "extra": 1}}}"#;
        assert_eq!(install(text, &want()), (Change::Same, None));
        // Its env must have what is written, other keys are not looked at.
        let w = Want { command: "/usr/local/bin/rapp".into(), env: vec![("RAPP_HOME".into(), "/d".into())] };
        assert_eq!(install(text, &w).0, Change::Fix { old: Some("/usr/local/bin/rapp".into()), item: true });
        assert!(!same(&json!({"command": "/usr/local/bin/rapp", "args": ["mcp", "x"]}), &want()));
    }

    /// T9: missing comma, comment, trailing comma: not JSON, with the line and column.
    #[test]
    fn bad_json_says_where() {
        assert_eq!(Doc::parse(b"{\n  \"a\": 1\n  \"b\": 2\n}").err(), Some(Shape::Bad { line: 3, col: 3 }));
        assert!(matches!(Doc::parse(b"{\n  // note\n  \"a\": 1\n}").err(), Some(Shape::Bad { line: 2, .. })));
        assert!(matches!(Doc::parse(b"{\"a\": 1,\n}").err(), Some(Shape::Bad { line: 2, col: 1 })));
        assert!(matches!(Doc::parse(b"{} x").err(), Some(Shape::Bad { line: 1, .. })));
        assert_eq!(m_shape(&Shape::Bad { line: 3, col: 3 }, "~/c.json"), "~/c.json 第 3 行第 3 列不是合法的 JSON，没有改。先把它改对，再运行 rapp mcp install。");
    }

    /// T10: the shapes not written.
    #[test]
    fn wrong_shapes() {
        assert_eq!(Doc::parse(b"[1]").err(), Some(Shape::NotObject));
        assert_eq!(Doc::parse(b"\"x\"").err(), Some(Shape::NotObject));
        assert_eq!(Doc::parse(br#"{"mcpServers": "x"}"#).err(), Some(Shape::ServersNotObject));
        assert_eq!(Doc::parse(br#"{"mcpServers": {}, "mcpServers": {}}"#).err(), Some(Shape::Dup("mcpServers")));
        assert_eq!(Doc::parse(br#"{"mcpServers": {"rapp": 1, "rapp": 2}}"#).err(), Some(Shape::Dup("rapp")));
        assert_eq!(m_shape(&Shape::Dup("rapp"), "p"), "p 里有两个 rapp，没有改。留一个，再运行 rapp mcp install。");
        assert_eq!(m_shape(&Shape::NotObject, "p"), "p 最外层不是一组设置（应该以 { 开头），没有改。");
        assert_eq!(m_shape(&Shape::ServersNotObject, "p"), "p 里的 mcpServers 不是一组设置，没有改。");
    }

    /// T11: a BOM is read and not written.
    #[test]
    fn bom_is_dropped() {
        let (c, new) = install("\u{feff}{\"a\": 1}", &want());
        assert_eq!(c, Change::Add);
        good(&new.unwrap(), &want());
    }

    /// T20 (pure part): out, the rest as it was, an empty mcpServers kept.
    #[test]
    fn uninstall_takes_only_rapp() {
        let text = format!("{{\"mcpServers\": {{\"notemd\": {NOTEMD}, \"rapp\": {{\"command\": \"/x\"}}}}}}");
        let (c, new) = plan_uninstall(&Doc::parse(text.as_bytes()).unwrap());
        assert_eq!(c, Change::Remove);
        let new = new.unwrap();
        assert!(new.contains(NOTEMD) && !new.contains("\"rapp\""), "{new}");
        let (_, new) = plan_uninstall(&Doc::parse(br#"{"mcpServers": {"rapp": 1}}"#).unwrap());
        assert_eq!(new.unwrap(), "{\n  \"mcpServers\": {}\n}\n");
        assert_eq!(plan_uninstall(&Doc::parse(br#"{"mcpServers": {"a": 1}}"#).unwrap()), (Change::NotThere, None));
        assert_eq!(plan_uninstall(&Doc::parse(b"{}").unwrap()), (Change::NotThere, None));
    }

    /// Review focus: CRLF files keep their values and come out as JSON.
    #[test]
    fn crlf_file_keeps_values_and_is_valid_json() {
        let text = "{\r\n  \"a\": {\r\n    \"b\": 1\r\n  },\r\n  \"mcpServers\": {}\r\n}\r\n";
        let new = install(text, &want()).1.unwrap();
        good(&new, &want());
        assert!(new.contains("{\r\n    \"b\": 1\r\n  }"), "{new:?}");
    }

    /// Review focus: keys with escapes come out as the same strings.
    #[test]
    fn escaped_keys_round_trip() {
        let text = r#"{"a\"b": 1, "\u00e9\n": 2, "mcpServers": {"x\\y": 3}}"#;
        let new = install(text, &want()).1.unwrap();
        let v = good(&new, &want());
        assert_eq!((&v["a\"b"], &v["é\n"], &v["mcpServers"]["x\\y"]), (&json!(1), &json!(2), &json!(3)));
    }

    /// M-OTHERS: the number and the names, five at most.
    #[test]
    fn others_are_counted_and_named() {
        assert_eq!(m_others(&[]), None);
        assert_eq!(m_others(&["notemd".into()]).unwrap(), "里面原有的 1 项（notemd）不动。");
        let many: Vec<String> = (1..=7).map(|i| format!("s{i}")).collect();
        assert_eq!(m_others(&many).unwrap(), "里面原有的 7 项（s1、s2、s3、s4、s5等）不动。");
    }

    /// T15: changed in between, or there now and not before.
    #[test]
    fn raced_is_any_change() {
        let t = SystemTime::UNIX_EPOCH;
        assert!(!raced(Some((t, 5)), Some((t, 5))));
        assert!(raced(Some((t, 5)), Some((t, 6))));
        assert!(raced(Some((t, 5)), Some((t + std::time::Duration::from_secs(1), 5))));
        assert!(raced(None, Some((t, 0))));
        assert!(!raced(None, None));
    }

    /// §6.1: the targets on Windows, the store install's first; only where the directory is there.
    #[test]
    fn windows_targets() {
        let d = tempfile::tempdir().unwrap();
        let (appdata, local) = (d.path().join("Roaming"), d.path().join("Local"));
        let pkg = local.join("Packages").join("Claude_pzs8sxrjxfjjc").join("LocalCache").join("Roaming").join("Claude");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::create_dir_all(local.join("Packages").join("Other_1")).unwrap();
        let env = Env { os: "windows", home: Some(d.path().into()), appdata: Some(appdata.clone()), localappdata: Some(local.clone()) };
        assert_eq!(env.candidates(), [pkg.join(FILE), appdata.join("Claude").join(FILE)]);
        assert_eq!(env.targets(), [pkg.join(FILE)]);
        std::fs::create_dir_all(appdata.join("Claude")).unwrap();
        assert_eq!(env.targets().len(), 2);
        assert_eq!(env.log_dirs(), [pkg.join("logs"), appdata.join("Claude").join("logs"), local.join("Claude").join("logs")]);
        let mac = Env { os: "macos", home: Some("/Users/a".into()), appdata: None, localappdata: None };
        assert_eq!(mac.candidates(), [PathBuf::from("/Users/a/Library/Application Support/Claude").join(FILE)]);
        assert!(Env { os: "linux", ..mac.clone() }.candidates().is_empty());
        assert!(Env { home: None, ..mac }.candidates().is_empty());
    }

    /// T22: two targets, one with bad JSON: the other is done, and it is a failure overall.
    #[test]
    fn two_targets_one_bad() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join(FILE), "{ nope").unwrap();
        let (said, done) = apply(&[a.join(FILE), b.join(FILE)], Some(&want()), false, None);
        assert_eq!(done, Done { changed: true, failed: true, all_same: false });
        assert_eq!(std::fs::read(a.join(FILE)).unwrap(), b"{ nope");
        good(&std::fs::read_to_string(b.join(FILE)).unwrap(), &want());
        let t = said.text();
        assert!(t.contains("不是合法的 JSON") && t.contains("加好了。"), "{t}");
        // Both good: both done.
        std::fs::write(a.join(FILE), "{}").unwrap();
        let (_, done) = apply(&[a.join(FILE), b.join(FILE)], Some(&want()), false, None);
        assert_eq!(done, Done { changed: true, failed: false, all_same: false });
        let (_, done) = apply(&[a.join(FILE), b.join(FILE)], Some(&want()), false, None);
        assert_eq!(done, Done { changed: false, failed: false, all_same: true });
    }

    /// §7.3 and R8.3: the closing words.
    #[test]
    fn closing_words() {
        use crate::mcp_proc::Claude;
        let changed = Done { changed: true, ..Default::default() };
        let running = || Claude::Running(SystemTime::UNIX_EPOCH);
        assert_eq!(closing(true, true, &changed, running), [M_DRY]);
        let c = closing(true, false, &changed, running);
        assert_eq!(c[1], "重开以后运行 rapp mcp check。");
        assert!(c[0].starts_with("Claude 正开着："), "{c:?}");
        assert_eq!(closing(true, false, &changed, || Claude::NotRunning)[0], "Claude 没开着。下次打开就生效。");
        assert_eq!(closing(true, false, &changed, || Claude::Unknown)[0], "Claude 开着的话：完全退出，再打开。它只在启动时读这个文件。");
        assert_eq!(closing(false, false, &changed, || Claude::NotRunning), ["Claude 没开着。下次打开就生效。"]);
        assert_eq!(closing(true, false, &Done { all_same: true, ..Default::default() }, running), ["运行 rapp mcp check 看通没通。"]);
        assert!(closing(true, false, &Done { failed: true, ..Default::default() }, running).is_empty());
    }

    /// R6.9 / T18 (pure part): the three cases of owner.token.
    #[test]
    fn only_the_owner() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(owner_gate(d.path()), Err(crate::ipc::OWNER_OLD_SERVICE));
        std::fs::write(d.path().join("owner.token"), " \n").unwrap();
        assert_eq!(owner_gate(d.path()), Err(M_OWNER_ONLY));
        std::fs::write(d.path().join("owner.token"), "t0k\n").unwrap();
        assert_eq!(owner_gate(d.path()), Ok(()));
    }

    /// T50 (pure part): one piece by default, both with --all or elsewhere, in §10's order; the JSON parses back.
    #[test]
    fn config_pieces() {
        let env = vec![("RAPP_HOME".to_string(), "/data/rapp".to_string())];
        let mac = config_text("macos", false, "/usr/local/bin/rapp", WIN_INSTALLED, &env, "/usr/local/bin/rapp", "/opt/rapp/rapp-cli");
        assert_eq!(mac.matches("把下面这段加进").count(), 1, "{mac}");
        assert!(mac.starts_with(&format!("rapp {}，/usr/local/bin/rapp\n", env!("CARGO_PKG_VERSION"))), "{mac}");
        assert!(mac.contains("~/Library/Application Support/Claude/claude_desktop_config.json") && !mac.contains("%APPDATA%"), "{mac}");
        let i = |s: &str| mac.find(s).unwrap_or_else(|| panic!("{s}: {mac}"));
        assert!(i("把下面这段加进") < i("{\n  \"mcpServers\"") && i("{\n  \"mcpServers\"") < i("文件里已经有") && i("文件里已经有") < i("改完要完全退出"));
        assert!(i("改完要完全退出") < i("不想手工改：rapp mcp install") && i("不想手工改") < i("装好后：rapp mcp check"));
        let json_of = |t: &str| -> Vec<Value> {
            t.split("\n{\n").skip(1).map(|p| serde_json::from_str(&format!("{{\n{}\n}}", p.split("\n}\n").next().unwrap()))).collect::<Result<_, _>>().unwrap()
        };
        assert_eq!(json_of(&mac), [json!({"mcpServers": {"rapp": {"command": "/usr/local/bin/rapp", "args": ["mcp"], "env": {"RAPP_HOME": "/data/rapp"}}}})]);
        let all = config_text("macos", true, "/usr/local/bin/rapp", WIN_INSTALLED, &[], "x", "/opt/rapp/rapp-cli");
        assert_eq!(all.matches("把下面这段加进").count(), 2);
        assert_eq!(all.matches(&format!("rapp {}，", env!("CARGO_PKG_VERSION"))).count(), 1, "the head once: {all}");
        assert!(all.contains(r"%APPDATA%\Claude\claude_desktop_config.json") && all.contains(r"%LOCALAPPDATA%\Packages\Claude_"), "{all}");
        assert!(all.contains("从官网或商店装的 Claude 读的是第一处；两处都有就两处都加。"));
        assert_eq!(json_of(&all)[1]["mcpServers"]["rapp"]["command"], WIN_INSTALLED, "JSON escapes the backslashes");
        assert_eq!(config_text("windows", false, "/m", WIN_INSTALLED, &[], "x", "/opt/rapp/rapp-cli").matches("把下面这段加进").count(), 1);
        assert_eq!(config_text("linux", false, "/m", WIN_INSTALLED, &[], "x", "/opt/rapp/rapp-cli").matches("把下面这段加进").count(), 2);
    }

    /// Linux (linux-parity #12): there is no Claude app there, so Claude Code's one line comes first, with this
    /// computer's rapp and the data directory settings; the two pieces stay, for a Mac or a Windows computer.
    #[test]
    fn on_linux_claude_code_comes_first() {
        let t = config_text("linux", false, "/usr/local/bin/rapp", WIN_INSTALLED, &[], "x", "/opt/rapp/rapp-cli");
        let line = "claude mcp add --scope user rapp -- /opt/rapp/rapp-cli mcp";
        assert!(t.contains("这台是 Linux，没有 Claude 应用") && t.contains(line), "{t}");
        assert!(t.find(line).unwrap() < t.find("把下面这段加进").unwrap(), "{t}");
        let env = vec![("RAPP_HOME".to_string(), "/data/my rapp".to_string())];
        let t = config_text("linux", false, "/m", WIN_INSTALLED, &env, "x", "/opt/rapp/rapp-cli");
        assert!(t.contains("claude mcp add --scope user rapp --env 'RAPP_HOME=/data/my rapp' -- /opt/rapp/rapp-cli mcp"), "{t}");
        assert!(!config_text("macos", false, "/m", WIN_INSTALLED, &[], "x", "/m").contains("claude mcp add"));
    }

    #[test]
    fn tilde_is_home() {
        if cfg!(windows) {
            return;
        }
        let home = Path::new("/Users/a");
        assert_eq!(tilde(Path::new("/Users/a/Library/x.json"), Some(home)), "~/Library/x.json");
        assert_eq!(tilde(Path::new("/Users/ab/x"), Some(home)), "/Users/ab/x");
        assert_eq!(tilde(Path::new("/opt/x"), None), "/opt/x");
    }
}
