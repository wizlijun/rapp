//! `rapp mcp check [--json]` (install/check spec 2026-12-30 §9): six checks, read only, over in 25 seconds. What is looked
//! at is gathered first (IO); each line is judged by a function that does no IO (R9.5), as `rapp doctor` does.

use crate::doctor::Level;
use crate::mcp_conf::{self, Doc, Env, Shape, Want};
use crate::mcp_proc::Claude;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The whole command (R9.4), the trial (§9.5), `--version` (R9.8), the service (§9.2).
const TOTAL: Duration = Duration::from_secs(25);
pub const TRIAL_LIMIT: Duration = Duration::from_secs(15);
const VERSION_WAIT: Duration = Duration::from_secs(3);
const SERVICE_WAIT: Duration = Duration::from_secs(5);
/// The first version with `rapp mcp` (F7).
const FIRST_MCP: &str = "0.15.296";
/// How much of the end of the log is read (P3), and how long a quoted line may be.
const LOG_TAIL: u64 = 64 << 10;
const QUOTE_MAX: usize = 200;
const LOG_FILE: &str = "mcp-server-rapp.log";
const MARK: &str = "rapp-mcp start ";
/// What makes a log line look like an error (§9.6), lower case.
const ERRORISH: [&str; 7] = ["error", "failed", "unexpectedly", "disconnected", "enoent", "eacces", "外部风险"];

const M_LOOK_IN_CLAUDE: &str = "在 Claude 的设置里找“开发者”或“扩展”里的本机 MCP 服务，看 rapp 那一行的状态";
const M_HERE: &str = "在自己的终端里运行 rapp mcp check";
const M_TELL_PM: &str = "升级 rApp；还不行把这一行交给项目经理";

/// One line of the check.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: &'static str,
    pub level: Level,
    pub what: &'static str,
    pub why: String,
    pub fix: Option<String>,
    /// Lines copied from the log, shown under it (R9.11).
    pub quoted: Vec<String>,
}

fn line(id: &'static str, level: Level, why: impl Into<String>, fix: Option<&str>) -> Line {
    let what = match id {
        "program" => "这个 rapp",
        "service" => "本机服务",
        "config" => "Claude 的配置",
        "restart" => "Claude 重开过没有",
        "trial" => "试跑",
        _ => "Claude 的日志",
    };
    Line { id, level, what, why: why.into(), fix: fix.map(String::from), quoted: Vec::new() }
}

/// Worse first: ✗, !, ?, ✓ (R9.9).
fn rank(l: Level) -> u8 {
    match l {
        Level::Fail => 3,
        Level::Warn => 2,
        Level::Skip => 1,
        Level::Ok => 0,
    }
}

fn cut(s: &str) -> String {
    crate::say::plain(s.trim()).chars().take(QUOTE_MAX).collect()
}

// ---------- 1, 2 ----------

pub fn program(version: &str, path: &str) -> Line {
    line("program", Level::Ok, format!("rapp {version}，{path}"), None)
}

pub fn service(up: bool) -> Line {
    match up {
        true => line("service", Level::Ok, "本机服务在运行", None),
        false => {
            let fix = crate::doctor::FIXES.iter().find(|(c, _)| *c == "doc_service_down").map(|(_, t)| *t);
            line("service", Level::Fail, crate::NOT_RUNNING, fix)
        }
    }
}

// ---------- 3 ----------

/// What one target's `rapp` item came to (§9.3).
#[derive(Clone, Debug, PartialEq)]
pub enum Conf {
    /// C1.
    Unreadable,
    /// C2.
    Bad(Shape),
    /// C3: no file, or no item.
    Missing,
    /// C4: why it cannot be used ("不是一组设置", "不在", "不能执行", "参数不是 mcp"), and the command.
    Unusable(&'static str, String),
    /// C5: the command and its version, older than `mcp`.
    Old(String, String),
    /// R9.8: its version could not be told.
    Unknown(String),
    /// C6: the command.
    Good(String),
}

/// "能用" (§6.3): the command, or why not.
pub fn usable(item: &Value) -> Result<String, (&'static str, String)> {
    if !item.is_object() {
        return Err(("不是一组设置", String::new()));
    }
    let command = item["command"].as_str().unwrap_or_default().to_string();
    let p = Path::new(&command);
    let meta = std::fs::metadata(p).ok().filter(|m| p.is_absolute() && m.is_file());
    let Some(meta) = meta else { return Err(("不在", command)) };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(("不能执行", command));
        }
    }
    #[cfg(not(unix))]
    let _ = meta;
    if item["args"] != json!(["mcp"]) {
        return Err(("参数不是 mcp", command));
    }
    Ok(command)
}

/// One line for each target (C0 when there is none); `shown` is how its path reads, named only when there are several.
pub fn config(confs: &[(String, Conf)], home: Option<&Path>) -> Vec<Line> {
    if confs.is_empty() {
        return vec![line("config", Level::Fail, "没找到 Claude 桌面版", Some("先装 Claude 桌面版并打开一次，再运行 rapp mcp install"))];
    }
    let many = confs.len() > 1;
    confs
        .iter()
        .map(|(shown, c)| {
            let t = |p: &str| mcp_conf::tilde_str(p, home);
            let mut l = match c {
                Conf::Unreadable => line("config", Level::Skip, "这个终端读不了 Claude 的配置（可能在沙箱里）", Some(M_HERE)),
                Conf::Bad(s) => {
                    let why = match s {
                        Shape::Bad { line, col } => format!("Claude 的配置第 {line} 行第 {col} 列不是合法的 JSON"),
                        Shape::NotObject => "Claude 的配置最外层不是一组设置".into(),
                        Shape::Dup(k) => format!("Claude 的配置里有两个 {k}"),
                        Shape::ServersNotObject => "Claude 的配置里的 mcpServers 不是一组设置".into(),
                    };
                    line("config", Level::Fail, why, Some("改对这个文件；同目录有 .rapp-backup 的话可以拿它换回去"))
                }
                Conf::Missing => line("config", Level::Fail, "Claude 的配置里没有 rapp", Some("rapp mcp install")),
                Conf::Unusable(why, p) => {
                    let why = match *why {
                        "不是一组设置" => "Claude 的配置里 rapp 这一项不是一组设置".to_string(),
                        "参数不是 mcp" => "Claude 的配置里 rapp 的参数不是 mcp".to_string(),
                        w => format!("Claude 的配置里 rapp 指的程序{w}：{}", t(p)),
                    };
                    line("config", Level::Fail, why, Some("rapp mcp install"))
                }
                Conf::Old(p, v) => line("config", Level::Fail, format!("装在 {} 的 rapp 是 {v}，还没有 mcp", t(p)), Some("升级 rApp，再运行 rapp mcp install")),
                Conf::Unknown(p) => line("config", Level::Warn, format!("看不出 {} 是哪个版本", t(p)), Some("rapp mcp install")),
                Conf::Good(p) => line("config", Level::Ok, format!("Claude 的配置里有 rapp：{}", t(p)), None),
            };
            if many {
                l.why += &format!("（{shown}）");
            }
            l
        })
        .collect()
}

/// The worst of the lines (R9.9).
pub fn worst(lines: &[Line]) -> Level {
    lines.iter().map(|l| l.level).max_by_key(|l| rank(*l)).unwrap_or(Level::Ok)
}

/// `X.Y.Z` older than `b`.
pub fn version_lt(a: &str, b: &str) -> bool {
    let n = |s: &str| -> Vec<u64> { s.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    n(a) < n(b)
}

/// `rapp X.Y.Z`: its version.
pub fn version_of(out: &str) -> Option<String> {
    let v = out.trim().strip_prefix("rapp ")?;
    let ok = v.split('.').count() == 3 && v.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    ok.then(|| v.to_string())
}

// ---------- 4 ----------

/// The times as people read them: `HH:MM` today, `MM-DD HH:MM` other days (R9.10).
pub fn hhmm(t: SystemTime, now: SystemTime) -> String {
    let (t, now) = (chrono::DateTime::<chrono::Local>::from(t), chrono::DateTime::<chrono::Local>::from(now));
    if t.date_naive() == now.date_naive() {
        t.format("%H:%M").to_string()
    } else {
        t.format("%m-%d %H:%M").to_string()
    }
}

/// §9.4: the line, and whether it was good by the process's start (for §9.6).
pub fn restart(config_ok: bool, tc: Option<SystemTime>, claude: Claude, tm: Option<SystemTime>, now: SystemTime) -> (Line, bool) {
    let skip = |why: &str| (line("restart", Level::Skip, why, None), false);
    if !config_ok {
        return skip("先把上一项弄好");
    }
    if let (Some(tm), Some(tc)) = (tm, tc) {
        if tm >= tc {
            return (line("restart", Level::Ok, format!("配置改了以后，Claude 起过 rapp（{}）", hhmm(tm, now)), None), false);
        }
    }
    match claude {
        Claude::NotRunning => skip("Claude 没开着；打开它就会读新配置"),
        Claude::Unknown => skip("看不出 Claude 是什么时候开的"),
        Claude::Running(tp) if tc.is_some_and(|tc| tp < tc) => {
            let why = format!("Claude 还没重开（配置 {} 改的，Claude 是 {} 开的）", hhmm(tc.unwrap_or(tp), now), hhmm(tp, now));
            (line("restart", Level::Warn, why, Some(mcp_conf::m_quit())), false)
        }
        Claude::Running(_) => (line("restart", Level::Ok, "配置改了以后 Claude 重开过", None), true),
    }
}

// ---------- 5 ----------

/// How the trial went (§9.5).
#[derive(Clone, Debug, PartialEq)]
pub enum Trial {
    NoStart(String),
    Risk,
    Exited(i32, String),
    Noise(String),
    Timeout,
    NotRunning,
    HostsErr(String),
    Good { tools: usize, hosts: usize },
}

pub fn trial(t: &Trial, planned: bool) -> Line {
    let (level, why, fix): (Level, String, Option<&str>) = match t {
        Trial::NoStart(e) => (Level::Fail, format!("起不来：{}", cut(e)), Some("rapp mcp install")),
        Trial::Risk => (Level::Fail, "起不来：这个终端在外部风险卡片里".into(), Some("换到自己的终端里运行 rapp mcp check")),
        Trial::Exited(code, e) if e.is_empty() => (Level::Fail, format!("起不来：退出码 {code}"), Some(M_TELL_PM)),
        Trial::Exited(code, e) => (Level::Fail, format!("起不来：退出码 {code}，{}", cut(e)), Some(M_TELL_PM)),
        Trial::Noise(l) => (Level::Fail, format!("它在协议的通道上写了别的东西：{}", cut(l)), Some(M_TELL_PM)),
        Trial::Timeout => (Level::Fail, "15 秒没回完".into(), Some("过一会儿再运行 rapp mcp check；还这样把这一行交给项目经理")),
        Trial::NotRunning => (
            Level::Fail,
            "起来了，但连不上本机服务".into(),
            Some("看第 2 项；第 2 项是 ✓ 的话，是 Claude 起它时找不到数据目录：在设了 RAPP_HOME 的终端里重新运行 rapp mcp install"),
        ),
        Trial::HostsErr(e) => (Level::Warn, format!("起来了，hosts 没查成：{}", cut(e)), Some("过一会儿再运行 rapp mcp check")),
        Trial::Good { tools, hosts } => (Level::Ok, format!("试跑通了：{tools} 个工具，看到 {hosts} 位 Host"), None),
    };
    let why = if planned { format!("（按将要装的那一项）{why}") } else { why };
    line("trial", level, why, fix)
}

/// The environment the Claude app gives a local server (§9.5, F3), then the item's `env`.
pub fn trial_env(os: &str, get: impl Fn(&str) -> Option<String>, item_env: &Value) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    let mut put = |k: &str| {
        if let Some(x) = get(k).filter(|x| !x.is_empty()) {
            v.push((k.into(), x));
        }
    };
    if os == "windows" {
        for k in ["SystemRoot", "USERPROFILE", "USERNAME", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"] {
            put(k);
        }
        let root = get("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        v.push(("PATH".into(), format!(r"{root}\System32")));
    } else {
        for k in ["HOME", "USER", "LOGNAME", "TMPDIR"] {
            put(k);
        }
        v.push(("PATH".into(), "/usr/bin:/bin:/usr/sbin:/sbin".into()));
    }
    for (k, x) in item_env.as_object().into_iter().flatten() {
        if let Some(x) = x.as_str() {
            v.retain(|(vk, _)| vk != k);
            v.push((k.clone(), x.into()));
        }
    }
    v
}

fn here_env(item_env: &Value) -> Vec<(String, String)> {
    trial_env(std::env::consts::OS, |k| std::env::var(k).ok(), item_env)
}

fn root_dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
    } else {
        PathBuf::from("/")
    }
}

/// Starts `command args` as the Claude app would and asks `initialize`, `tools/list` and `hosts` (never `say`, `read`,
/// `wait`); killed after `limit`.
pub async fn trial_run(command: &str, args: &[String], env: &[(String, String)], limit: Duration) -> Trial {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let mut child = match tokio::process::Command::new(command)
        .args(args)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(root_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return Trial::NoStart(e.to_string()),
    };
    let (Some(mut stdin), Some(stdout), Some(mut stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Trial::NoStart("没有标准输入输出".into());
    };
    let errs = tokio::spawn(async move {
        let mut b = Vec::new();
        let _ = (&mut stderr).take(64 << 10).read_to_end(&mut b).await;
        String::from_utf8_lossy(&b).into_owned()
    });
    let first_err = |errs: tokio::task::JoinHandle<String>| async move {
        let text = tokio::time::timeout(Duration::from_secs(1), errs).await.ok().and_then(Result::ok).unwrap_or_default();
        text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with(MARK)).unwrap_or_default().to_string()
    };
    let newest = crate::mcp::PROTOCOLS[0];
    let talk = async {
        let mut out = BufReader::new(stdout).lines();
        let send = |v: Value| format!("{v}\n");
        let mut got: Vec<Value> = Vec::new();
        let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": newest, "capabilities": {}, "clientInfo": {"name": "rapp-mcp-check", "version": env!("CARGO_PKG_VERSION")}}});
        let _ = stdin.write_all(send(init).as_bytes()).await;
        let _ = stdin.flush().await;
        let mut asked_rest = false;
        loop {
            let want_ids: &[i64] = if asked_rest { &[2, 3] } else { &[1] };
            if want_ids.iter().all(|id| got.iter().any(|g| g["id"] == *id)) {
                if asked_rest {
                    break;
                }
                asked_rest = true;
                for m in [
                    json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                    json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
                    json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "hosts", "arguments": {}}}),
                ] {
                    let _ = stdin.write_all(send(m).as_bytes()).await;
                }
                let _ = stdin.flush().await;
                continue;
            }
            match out.next_line().await {
                Ok(Some(l)) if l.trim().is_empty() => {}
                Ok(Some(l)) => match serde_json::from_str::<Value>(&l) {
                    Ok(v) if v.is_object() => got.push(v),
                    _ => return Err(Trial::Noise(l)),
                },
                _ => {
                    let code = child.wait().await.ok().and_then(|s| s.code()).unwrap_or(-1);
                    if code == 6 && !asked_rest {
                        return Err(Trial::Risk);
                    }
                    return Err(Trial::Exited(code, String::new()));
                }
            }
        }
        drop(stdin);
        let _ = child.wait().await;
        Ok(got)
    };
    let r = tokio::time::timeout(limit, talk).await;
    let got = match r {
        Err(_) => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            return Trial::Timeout;
        }
        Ok(Err(Trial::Exited(code, _))) => return Trial::Exited(code, first_err(errs).await),
        Ok(Err(t)) => {
            let _ = child.start_kill();
            return t;
        }
        Ok(Ok(got)) => got,
    };
    let by = |id: i64| got.iter().find(|g| g["id"] == id).cloned().unwrap_or_default();
    let tools = by(2)["result"]["tools"].as_array().map_or(0, Vec::len);
    let hosts = &by(3)["result"];
    if hosts["isError"] == true {
        if hosts["structuredContent"]["error"] == "not_running" {
            return Trial::NotRunning;
        }
        return Trial::HostsErr(hosts["content"][0]["text"].as_str().unwrap_or("没有说为什么").to_string());
    }
    if hosts.is_null() {
        return Trial::HostsErr(by(3)["error"]["message"].as_str().unwrap_or("没有回答").to_string());
    }
    Trial::Good { tools, hosts: hosts["structuredContent"]["hosts"].as_array().map_or(0, Vec::len) }
}

// ---------- 6 ----------

/// What could be read of Claude's log of rapp (§9.6).
#[derive(Clone, Debug, PartialEq)]
pub enum Log {
    Unreadable,
    Missing,
    Text(String),
}

/// What the log says: the last start mark's time and version, the last lines, the error-like ones since that mark.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogFacts {
    pub marked: bool,
    pub tm: Option<SystemTime>,
    pub vm: Option<String>,
    pub last: Vec<String>,
    pub errs: Vec<String>,
}

pub fn log_facts(text: &str) -> LogFacts {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty()).collect();
    let last = lines.iter().rev().take(3).rev().map(|l| cut(l)).collect();
    let Some(i) = lines.iter().rposition(|l| l.contains(MARK)) else { return LogFacts { last, ..Default::default() } };
    let mark = &lines[i][lines[i].find(MARK).unwrap_or(0)..];
    let key = |k: &str| mark.split_whitespace().find_map(|w| w.strip_prefix(k)).map(String::from);
    let tm = key("at=").and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok()).map(SystemTime::from);
    let errs: Vec<String> = lines[i + 1..].iter().filter(|l| {
        let low = l.to_lowercase();
        ERRORISH.iter().any(|e| low.contains(e))
    }).map(|l| cut(l)).collect();
    let errs = errs[errs.len().saturating_sub(3)..].to_vec();
    LogFacts { marked: true, tm, vm: key("version="), last, errs }
}

/// §9.6's line.
pub fn log(l: &Log, restart_by_proc: bool, version: &str, now: SystemTime) -> Line {
    let text = match l {
        Log::Unreadable => return line("log", Level::Skip, "这个终端读不了 Claude 的日志（可能在沙箱里）", Some(M_HERE)),
        Log::Missing if restart_by_proc => return line("log", Level::Warn, "Claude 重开过，却没有起 rapp：它读的可能不是这份配置", Some(M_LOOK_IN_CLAUDE)),
        Log::Missing => return line("log", Level::Skip, "Claude 还没起过 rapp", None),
        Log::Text(t) => t,
    };
    let f = log_facts(text);
    if !f.marked {
        let mut l = line("log", Level::Warn, "Claude 试过起 rapp，日志里没有 rapp 的启动记号。最后几行：", Some("运行 rapp mcp install，重开 Claude"));
        l.quoted = f.last;
        return l;
    }
    let when = f.tm.map(|t| hhmm(t, now)).unwrap_or_else(|| "?".into());
    let vm = f.vm.clone().unwrap_or_else(|| "?".into());
    let newer = if vm != version { format!("；现在这个是 {version}，重开 Claude 就换成新的") } else { String::new() };
    if !f.errs.is_empty() {
        let mut l = line("log", Level::Warn, format!("Claude 上次 {when} 起了 rapp（{vm}）{newer}，之后日志里有："), Some(M_LOOK_IN_CLAUDE));
        l.quoted = f.errs;
        return l;
    }
    line("log", Level::Ok, format!("Claude 上次 {when} 起了 rapp（{vm}），没有报错{newer}"), None)
}

/// The end of the log (P3): the last 64 KiB, bad bytes replaced, a line cut at the start dropped.
pub fn read_tail(path: &Path) -> Log {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Log::Missing,
        Err(_) => return Log::Unreadable,
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(LOG_TAIL);
    if f.seek(SeekFrom::Start(from)).is_err() {
        return Log::Unreadable;
    }
    let mut b = Vec::new();
    if f.take(LOG_TAIL).read_to_end(&mut b).is_err() {
        return Log::Unreadable;
    }
    let mut text = String::from_utf8_lossy(&b).into_owned();
    if from > 0 {
        text = text.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or_default();
    }
    Log::Text(text)
}

/// The first of the log directories that has rapp's log (§9.6); a directory that cannot be read is said so.
fn find_log(dirs: &[PathBuf]) -> Log {
    for d in dirs {
        match std::fs::metadata(d.join(LOG_FILE)) {
            Ok(_) => return read_tail(&d.join(LOG_FILE)),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Log::Unreadable,
            Err(_) => {}
        }
    }
    Log::Missing
}

// ---------- gathering ----------

/// One target looked at: how it reads, its item, its modification time.
struct Looked {
    shown: String,
    conf: Conf,
    item: Option<Value>,
    mtime: Option<SystemTime>,
}

async fn look(target: &Path, home: Option<&Path>) -> Looked {
    let shown = mcp_conf::tilde(target, home);
    let mtime = std::fs::metadata(target).ok().and_then(|m| m.modified().ok());
    let done = |conf, item| Looked { shown: shown.clone(), conf, item, mtime };
    let bytes = match std::fs::read(target) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return done(Conf::Missing, None),
        Err(_) => return done(Conf::Unreadable, None),
    };
    let doc = match Doc::parse(&bytes) {
        Ok(d) => d,
        Err(s) => return done(Conf::Bad(s), None),
    };
    let Some(item) = doc.rapp() else { return done(Conf::Missing, None) };
    let command = match usable(&item) {
        Ok(c) => c,
        Err((why, c)) => return done(Conf::Unusable(why, c), Some(item)),
    };
    let me = std::env::current_exe().ok().and_then(|p| std::fs::canonicalize(p).ok());
    if me.is_some() && std::fs::canonicalize(&command).ok() == me {
        return done(Conf::Good(command), Some(item));
    }
    let conf = match probe_version(&command, &item["env"]).await {
        None => Conf::Unknown(command),
        Some(v) if version_lt(&v, FIRST_MCP) => Conf::Old(command, v),
        Some(_) => Conf::Good(command),
    };
    done(conf, Some(item))
}

/// `<command> --version` within 3 seconds (R9.8).
async fn probe_version(command: &str, env: &Value) -> Option<String> {
    let mut c = tokio::process::Command::new(command);
    c.arg("--version").env_clear().envs(here_env(env)).current_dir(root_dir()).stdin(std::process::Stdio::null()).kill_on_drop(true);
    let o = tokio::time::timeout(VERSION_WAIT, c.output()).await.ok()?.ok()?;
    version_of(&String::from_utf8_lossy(&o.stdout))
}

/// All six, judged: the lines in order (R9.2).
pub async fn gather(env: &Env, up: bool, deadline: tokio::time::Instant) -> Vec<Line> {
    let home = env.home.as_deref();
    let version = env!("CARGO_PKG_VERSION");
    let now = SystemTime::now();
    let exe = std::env::current_exe().map(|p| mcp_conf::tilde(&p, home)).unwrap_or_else(|_| "?".into());
    let mut lines = vec![program(version, &exe), service(up)];
    let late = |id: &'static str| line(id, Level::Skip, "没查完", Some("过一会儿再运行 rapp mcp check"));
    let targets = env.targets();
    let dirs = env.log_dirs();
    let looked = async {
        let mut v = Vec::new();
        for t in &targets {
            v.push(look(t, home).await);
        }
        v
    };
    let Ok(looked) = tokio::time::timeout_at(deadline, looked).await else {
        lines.extend(["config", "restart", "trial", "log"].map(late));
        return lines;
    };
    let confs: Vec<(String, Conf)> = looked.iter().map(|l| (l.shown.clone(), l.conf.clone())).collect();
    let config_lines = config(&confs, home);
    let config_ok = worst(&config_lines) == Level::Ok;
    let tc = looked.iter().filter_map(|l| l.mtime).max();
    // What to try: the first good one, or what install would write (§9.5).
    let (item, planned) = match (config_ok, looked.iter().find(|l| matches!(l.conf, Conf::Good(_))).and_then(|l| l.item.clone())) {
        (true, Some(i)) => (Some(i), false),
        _ => (Want::here().map(|w| w.value()), true),
    };
    let tried = async {
        match &item {
            Some(i) => {
                let args: Vec<String> = i["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect();
                trial_run(i["command"].as_str().unwrap_or_default(), &args, &here_env(&i["env"]), TRIAL_LIMIT).await
            }
            None => Trial::NoStart(mcp_conf::M_NO_SELF.into()),
        }
    };
    let side = async {
        let claude = tokio::task::spawn_blocking(crate::mcp_proc::claude).await.unwrap_or(Claude::Unknown);
        let log = tokio::task::spawn_blocking(move || find_log(&dirs)).await.unwrap_or(Log::Unreadable);
        (claude, log)
    };
    let (tried, side) = tokio::join!(tokio::time::timeout_at(deadline, tried), tokio::time::timeout_at(deadline, side));
    lines.extend(config_lines);
    match side {
        Ok((claude, log_read)) => {
            let tm = match &log_read {
                Log::Text(t) => log_facts(t).tm,
                _ => None,
            };
            let (r, by_proc) = restart(config_ok, tc, claude, tm, now);
            lines.push(r);
            lines.push(match tried {
                Ok(t) => trial(&t, planned),
                Err(_) => late("trial"),
            });
            lines.push(log(&log_read, by_proc, version, now));
        }
        Err(_) => {
            lines.push(late("restart"));
            lines.push(match tried {
                Ok(t) => trial(&t, planned),
                Err(_) => late("trial"),
            });
            lines.push(late("log"));
        }
    }
    lines
}

/// The words as printed (R9.2, R9.6, R9.11).
pub fn render(lines: &[Line]) -> String {
    let mut out: Vec<String> = Vec::new();
    for l in lines {
        let fix = l.fix.as_deref().filter(|_| l.level != Level::Ok).map(|f| format!(" → {f}")).unwrap_or_default();
        out.push(format!("{} {}{fix}", l.level.mark(), l.why));
        out.extend(l.quoted.iter().map(|q| format!("  {q}")));
    }
    out.push(String::new());
    match steps(lines) {
        0 => {
            out.push("都好了。在 Claude 里新开一个对话，说“列出我的 Host”。".into());
            out.push("Claude 里还是没有：在 Claude 的设置里找“开发者”或“扩展”里的本机 MCP 服务，看 rapp 那一行的状态。".into());
        }
        n => out.push(format!("还差 {n} 步。")),
    }
    out.join("\n") + "\n"
}

/// ✗ and ! together.
pub fn steps(lines: &[Line]) -> usize {
    lines.iter().filter(|l| matches!(l.level, Level::Fail | Level::Warn)).count()
}

/// R9.7.
pub fn to_json(lines: &[Line]) -> Value {
    let checks: Vec<Value> = lines
        .iter()
        .map(|l| {
            let fix = l.fix.as_ref().filter(|_| l.level != Level::Ok);
            json!({"id": l.id, "level": l.level.as_str(), "what": l.what, "why": l.why, "fix": fix, "args": {"lines": l.quoted}})
        })
        .collect();
    json!({"ok": steps(lines) == 0, "version": env!("CARGO_PKG_VERSION"), "steps": steps(lines), "checks": checks})
}

/// 0 nothing ✗ or !, 8 ! only, 1 some ✗ (§5.2).
pub fn exit_code(lines: &[Line]) -> i32 {
    match worst(lines) {
        Level::Fail => 1,
        Level::Warn => 8,
        _ => 0,
    }
}

/// `rapp mcp check`: the exit code. Writes nothing, says nothing to any Host (R9.1).
pub async fn run(json: bool) -> i32 {
    let deadline = tokio::time::Instant::now() + TOTAL;
    // A card marked 外部风险 ends here with 6 (R6.8).
    let up = crate::ipc::call(json!({"cmd": "risk_check"}), SERVICE_WAIT).await.is_ok();
    let lines = gather(&Env::here(), up, deadline).await;
    if json {
        println!("{}", to_json(&lines));
    } else {
        print!("{}", render(&lines));
    }
    exit_code(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000;

    fn at(s: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(s)
    }

    fn rfc(t: SystemTime) -> String {
        chrono::DateTime::<chrono::Utc>::from(t).format("%Y-%m-%dT%H:%M:%SZ").to_string()
    }

    /// T30 §9.1, §9.2.
    #[test]
    fn program_and_service() {
        assert_eq!(program("0.15.301", "/usr/local/bin/rapp").why, "rapp 0.15.301，/usr/local/bin/rapp");
        assert_eq!(service(true).level, Level::Ok);
        let s = service(false);
        assert_eq!((s.level, s.why.as_str(), s.fix.as_deref()), (Level::Fail, "本机的 rApp 服务没有在运行", Some("打开 rApp；还不行就重新安装 rApp")));
    }

    /// T30 §9.3: every row.
    #[test]
    fn config_rows() {
        let one = |c: Conf| config(&[("~/c.json".into(), c)], None).remove(0);
        let c0 = config(&[], None);
        assert_eq!((c0[0].level, c0[0].why.as_str()), (Level::Fail, "没找到 Claude 桌面版"));
        assert_eq!(c0[0].fix.as_deref(), Some("先装 Claude 桌面版并打开一次，再运行 rapp mcp install"));
        let c1 = one(Conf::Unreadable);
        assert_eq!((c1.level, c1.fix.as_deref()), (Level::Skip, Some("在自己的终端里运行 rapp mcp check")));
        let c2 = one(Conf::Bad(Shape::Bad { line: 4, col: 7 }));
        assert_eq!((c2.level, c2.why.as_str()), (Level::Fail, "Claude 的配置第 4 行第 7 列不是合法的 JSON"));
        assert_eq!(c2.fix.as_deref(), Some("改对这个文件；同目录有 .rapp-backup 的话可以拿它换回去"));
        assert_eq!(one(Conf::Bad(Shape::Dup("mcpServers"))).why, "Claude 的配置里有两个 mcpServers");
        let c3 = one(Conf::Missing);
        assert_eq!((c3.level, c3.why.as_str(), c3.fix.as_deref()), (Level::Fail, "Claude 的配置里没有 rapp", Some("rapp mcp install")));
        assert_eq!(one(Conf::Unusable("不在", "/x/rapp".into())).why, "Claude 的配置里 rapp 指的程序不在：/x/rapp");
        assert_eq!(one(Conf::Unusable("不能执行", "/x/rapp".into())).why, "Claude 的配置里 rapp 指的程序不能执行：/x/rapp");
        assert_eq!(one(Conf::Unusable("参数不是 mcp", "/x".into())).why, "Claude 的配置里 rapp 的参数不是 mcp");
        let c5 = one(Conf::Old("/x/rapp".into(), "0.15.290".into()));
        assert_eq!((c5.level, c5.why.as_str(), c5.fix.as_deref()), (Level::Fail, "装在 /x/rapp 的 rapp 是 0.15.290，还没有 mcp", Some("升级 rApp，再运行 rapp mcp install")));
        let u = one(Conf::Unknown("/x/rapp".into()));
        assert_eq!((u.level, u.why.as_str()), (Level::Warn, "看不出 /x/rapp 是哪个版本"));
        let c6 = one(Conf::Good("/usr/local/bin/rapp".into()));
        assert_eq!((c6.level, c6.why.as_str()), (Level::Ok, "Claude 的配置里有 rapp：/usr/local/bin/rapp"));
        // Several targets: a line each, named; the item is as bad as the worst (R9.9).
        let two = config(&[("a".into(), Conf::Good("/r".into())), ("b".into(), Conf::Unreadable)], None);
        assert_eq!(two.len(), 2);
        assert!(two[0].why.ends_with("（a）") && two[1].why.ends_with("（b）"));
        assert_eq!(worst(&two), Level::Skip);
        assert_eq!(worst(&[c6.clone(), u.clone(), c1.clone()]), Level::Warn);
        assert_eq!(worst(&[u, c3]), Level::Fail);
    }

    /// §6.3 "能用".
    #[cfg(unix)]
    #[test]
    fn usable_items() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let prog = d.path().join("rapp");
        std::fs::write(&prog, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o644)).unwrap();
        let p = prog.display().to_string();
        assert_eq!(usable(&json!("x")).unwrap_err().0, "不是一组设置");
        assert_eq!(usable(&json!({"command": "rapp", "args": ["mcp"]})).unwrap_err().0, "不在");
        assert_eq!(usable(&json!({"command": "/nope/rapp", "args": ["mcp"]})).unwrap_err().0, "不在");
        assert_eq!(usable(&json!({"command": d.path(), "args": ["mcp"]})).unwrap_err().0, "不在");
        assert_eq!(usable(&json!({"command": p, "args": ["mcp"]})).unwrap_err().0, "不能执行");
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(usable(&json!({"command": p, "args": []})).unwrap_err().0, "参数不是 mcp");
        assert_eq!(usable(&json!({"command": p, "args": ["mcp"]})), Ok(p));
    }

    #[test]
    fn versions() {
        assert!(version_lt("0.15.290", "0.15.296") && version_lt("0.9.999", "0.15.0") && !version_lt("0.15.296", "0.15.296") && !version_lt("1.0.0", "0.15.296"));
        assert_eq!(version_of("rapp 0.15.301\n").as_deref(), Some("0.15.301"));
        for bad in ["0.15.301", "rapp x.y.z", "rapp 0.15", "hello", ""] {
            assert_eq!(version_of(bad), None, "{bad}");
        }
    }

    /// T30 §9.4, T31, T37: every row; with a fresh mark the process is not looked at.
    #[test]
    fn restart_rows() {
        let now = at(T0 + 3600);
        let tc = Some(at(T0));
        let r = |ok, claude, tm| restart(ok, tc, claude, tm, now);
        let (l, _) = r(false, Claude::Running(at(T0 + 10)), None);
        assert_eq!((l.level, l.why.as_str()), (Level::Skip, "先把上一项弄好"));
        let (l, by) = r(true, Claude::Unknown, Some(at(T0 + 5)));
        assert_eq!(l.level, Level::Ok);
        assert!(l.why.starts_with("配置改了以后，Claude 起过 rapp（") && !by, "{}", l.why);
        assert_eq!(r(true, Claude::NotRunning, None).0.why, "Claude 没开着；打开它就会读新配置");
        assert_eq!(r(true, Claude::NotRunning, None).0.level, Level::Skip);
        assert_eq!(r(true, Claude::Unknown, Some(at(T0 - 5))).0.why, "看不出 Claude 是什么时候开的");
        let (l, _) = r(true, Claude::Running(at(T0 - 600)), None);
        assert_eq!(l.level, Level::Warn);
        assert!(l.why.starts_with("Claude 还没重开（配置 ") && l.why.contains(" 改的，Claude 是 ") && l.why.ends_with(" 开的）"), "{}", l.why);
        assert_eq!(l.fix.as_deref(), Some(mcp_conf::m_quit()));
        let (l, by) = r(true, Claude::Running(at(T0 + 1)), None);
        assert_eq!((l.level, l.why.as_str(), by), (Level::Ok, "配置改了以后 Claude 重开过", true));
    }

    /// R9.10.
    #[test]
    fn times_read_as_people_read_them() {
        let now = SystemTime::now();
        let t = hhmm(now, now);
        assert!(t.len() == 5 && t.as_bytes()[2] == b':', "{t}");
        let other = hhmm(now - Duration::from_secs(3 * 86_400), now);
        assert!(other.len() == 11 && other.as_bytes()[2] == b'-' && other.as_bytes()[5] == b' ', "{other}");
    }

    /// T30 §9.5: every row; T31: what install would write is marked.
    #[test]
    fn trial_rows() {
        let rows = [
            (Trial::NoStart("No such file".into()), Level::Fail, "起不来：No such file", Some("rapp mcp install")),
            (Trial::Risk, Level::Fail, "起不来：这个终端在外部风险卡片里", Some("换到自己的终端里运行 rapp mcp check")),
            (Trial::Exited(3, "oops".into()), Level::Fail, "起不来：退出码 3，oops", Some(M_TELL_PM)),
            (Trial::Noise("hello".into()), Level::Fail, "它在协议的通道上写了别的东西：hello", Some(M_TELL_PM)),
            (Trial::Timeout, Level::Fail, "15 秒没回完", Some("过一会儿再运行 rapp mcp check；还这样把这一行交给项目经理")),
            (Trial::NotRunning, Level::Fail, "起来了，但连不上本机服务", None),
            (Trial::HostsErr("忙".into()), Level::Warn, "起来了，hosts 没查成：忙", Some("过一会儿再运行 rapp mcp check")),
            (Trial::Good { tools: 4, hosts: 7 }, Level::Ok, "试跑通了：4 个工具，看到 7 位 Host", None),
        ];
        for (t, level, why, fix) in rows {
            let l = trial(&t, false);
            assert_eq!((l.level, l.why.as_str()), (level, why), "{t:?}");
            if let Some(f) = fix {
                assert_eq!(l.fix.as_deref(), Some(f), "{t:?}");
            }
        }
        assert!(trial(&Trial::NotRunning, false).fix.unwrap().contains("在设了 RAPP_HOME 的终端里重新运行 rapp mcp install"));
        assert_eq!(trial(&Trial::Good { tools: 4, hosts: 7 }, true).why, "（按将要装的那一项）试跑通了：4 个工具，看到 7 位 Host");
        assert_eq!(trial(&Trial::Noise("x".repeat(500)), false).why.chars().count(), "它在协议的通道上写了别的东西：".chars().count() + 200);
    }

    /// T33: only what the Claude app gives, then the item's env; RAPP_TERM/RAPP_HOME/RAPP_LOCAL not passed on.
    #[test]
    fn the_trials_environment() {
        let parent = |k: &str| match k {
            "HOME" => Some("/Users/a".to_string()),
            "USER" => Some("a".into()),
            "RAPP_TERM" | "RAPP_LOCAL" | "RAPP_HOME" | "SECRET" => Some("x".into()),
            "SystemRoot" => Some(r"C:\Windows".into()),
            "USERPROFILE" => Some(r"C:\Users\a".into()),
            _ => None,
        };
        let env = trial_env("macos", parent, &json!({"RAPP_LOCAL": "/data/local"}));
        assert_eq!(env, [("HOME".to_string(), "/Users/a".to_string()), ("USER".into(), "a".into()), ("PATH".into(), "/usr/bin:/bin:/usr/sbin:/sbin".into()), ("RAPP_LOCAL".into(), "/data/local".into())]);
        let win = trial_env("windows", parent, &json!(null));
        assert_eq!(win, [("SystemRoot".to_string(), r"C:\Windows".to_string()), ("USERPROFILE".into(), r"C:\Users\a".into()), ("PATH".into(), r"C:\Windows\System32".into())]);
    }

    fn log_with(lines: &[String]) -> Log {
        Log::Text(lines.join("\n") + "\n")
    }

    /// T36 and §9.6's rows.
    #[test]
    fn log_rows() {
        let now = at(T0 + 60);
        let v = env!("CARGO_PKG_VERSION");
        let mark = |t: u64, ver: &str| format!("2026-12-30T05:10:00.000Z [rapp] [info] rapp-mcp start version={ver} service=up at={}", rfc(at(t)));
        assert_eq!(log(&Log::Unreadable, false, v, now).level, Level::Skip);
        let l = log(&Log::Missing, true, v, now);
        assert_eq!((l.level, l.why.as_str(), l.fix.as_deref()), (Level::Warn, "Claude 重开过，却没有起 rapp：它读的可能不是这份配置", Some(M_LOOK_IN_CLAUDE)));
        assert_eq!(log(&Log::Missing, false, v, now).why, "Claude 还没起过 rapp");
        // No mark: the last three lines.
        let l = log(&log_with(&["a".into(), "b".into(), "".into(), "c".into(), "d".into()]), false, v, now);
        assert_eq!((l.level, l.quoted.clone()), (Level::Warn, vec!["b".to_string(), "c".into(), "d".into()]));
        assert_eq!(l.fix.as_deref(), Some("运行 rapp mcp install，重开 Claude"));
        // An old mark with errors before a new clean one: good.
        let lines = vec![mark(T0 - 900, "0.15.296"), "Server disconnected".into(), mark(T0, v), "[info] Message from server".into()];
        let l = log(&log_with(&lines), false, v, now);
        assert_eq!(l.level, Level::Ok);
        assert!(l.why.starts_with("Claude 上次 ") && l.why.ends_with(&format!("起了 rapp（{v}），没有报错")), "{}", l.why);
        assert_eq!(log_facts(&lines.join("\n")).tm, Some(at(T0)));
        // A new mark and then a disconnect: the error-like lines, three at most.
        let mut lines = vec![mark(T0, v)];
        lines.extend(["Server disconnected. For troubleshooting…", "x error 1", "ENOENT here", "fine", "Failed again"].map(String::from));
        let l = log(&log_with(&lines), false, v, now);
        assert_eq!(l.level, Level::Warn);
        assert_eq!(l.quoted, ["x error 1", "ENOENT here", "Failed again"]);
        assert!(l.why.ends_with("，之后日志里有："), "{}", l.why);
        // Another version: said, the level kept (R9.12).
        let l = log(&log_with(&[mark(T0, "0.15.296")]), false, v, now);
        assert_eq!(l.level, Level::Ok);
        assert!(l.why.ends_with(&format!("；现在这个是 {v}，重开 Claude 就换成新的")) || v == "0.15.296", "{}", l.why);
    }

    /// T36: only the last 64 KiB; a mark beyond that is not seen; a cut line (and a cut character) dropped.
    #[test]
    fn log_tail_cut_mid_char() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(LOG_FILE);
        let mark = format!("rapp-mcp start version=0.15.301 service=up at={}", rfc(at(T0)));
        let pad = "好".repeat(30_000);
        std::fs::write(&p, format!("{mark}\n{pad}\nlast line\n")).unwrap();
        let Log::Text(t) = read_tail(&p) else { panic!() };
        assert!(t.len() <= LOG_TAIL as usize && !t.contains("rapp-mcp start") && t.ends_with("last line\n"));
        assert!(!log_facts(&t).marked);
        std::fs::write(&p, format!("{pad}\n{mark}\nok\n")).unwrap();
        let Log::Text(t) = read_tail(&p) else { panic!() };
        assert!(log_facts(&t).marked && !t.starts_with('好'), "the cut line is dropped");
        assert_eq!(read_tail(&d.path().join("none")), Log::Missing);
        assert_eq!(find_log(&[d.path().join("x"), d.path().to_path_buf()]), read_tail(&p));
        assert_eq!(find_log(&[d.path().join("x")]), Log::Missing);
    }

    fn l(id: &'static str, level: Level) -> Line {
        line(id, level, "x", Some("y"))
    }

    /// T38, T39 (pure part), R9.6.
    #[test]
    fn the_ending_and_the_exit() {
        let all = |v: &[Level]| -> Vec<Line> { v.iter().map(|lv| l("trial", *lv)).collect() };
        assert_eq!(exit_code(&all(&[Level::Ok, Level::Skip])), 0);
        assert_eq!(exit_code(&all(&[Level::Ok, Level::Warn, Level::Skip])), 8);
        assert_eq!(exit_code(&all(&[Level::Warn, Level::Fail])), 1);
        let r = render(&all(&[Level::Ok, Level::Skip]));
        assert!(r.ends_with("\n\n都好了。在 Claude 里新开一个对话，说“列出我的 Host”。\nClaude 里还是没有：在 Claude 的设置里找“开发者”或“扩展”里的本机 MCP 服务，看 rapp 那一行的状态。\n"), "{r}");
        assert!(r.starts_with("✓ x\n? x → y\n"), "{r}");
        let r = render(&all(&[Level::Warn, Level::Fail, Level::Ok]));
        assert!(r.ends_with("\n\n还差 2 步。\n") && r.starts_with("! x → y\n✗ x → y\n✓ x\n"), "{r}");
        let mut q = l("log", Level::Warn);
        q.quoted = vec!["one".into(), "two".into()];
        assert!(render(&[q.clone()]).starts_with("! x → y\n  one\n  two\n"));
        let j = to_json(&[l("program", Level::Ok), q]);
        assert_eq!((&j["ok"], &j["steps"], &j["version"]), (&json!(false), &json!(1), &json!(env!("CARGO_PKG_VERSION"))));
        assert_eq!(j["checks"][0], json!({"id": "program", "level": "ok", "what": "这个 rapp", "why": "x", "fix": null, "args": {"lines": []}}));
        assert_eq!(j["checks"][1]["fix"], "y");
    }

    #[cfg(unix)]
    fn script(d: &Path, name: &str, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let p = d.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.display().to_string()
    }

    /// T34: a program that never answers (with a child holding its pipes) is killed in time.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_trial_that_never_ends() {
        let d = tempfile::tempdir().unwrap();
        let s = script(d.path(), "hang", "sleep 100 &\nexec sleep 100");
        let t0 = std::time::Instant::now();
        assert_eq!(trial_run(&s, &["mcp".into()], &here_env(&Value::Null), TRIAL_LIMIT).await, Trial::Timeout);
        let took = t0.elapsed();
        assert!(took >= TRIAL_LIMIT && took < TRIAL_LIMIT + Duration::from_secs(4), "{took:?}");
    }

    /// T35: noise on stdout; an exit 3 with its stderr (the start mark skipped); exit 6; no program.
    #[cfg(unix)]
    #[tokio::test]
    async fn trials_that_go_wrong() {
        let d = tempfile::tempdir().unwrap();
        let env = here_env(&Value::Null);
        let noise = script(d.path(), "noise", "echo hello there\nsleep 5");
        assert_eq!(trial_run(&noise, &[], &env, TRIAL_LIMIT).await, Trial::Noise("hello there".into()));
        let three = script(d.path(), "three", "echo 'rapp-mcp start version=0 service=down at=x' >&2\necho 'no such thing' >&2\nexit 3");
        assert_eq!(trial_run(&three, &[], &env, TRIAL_LIMIT).await, Trial::Exited(3, "no such thing".into()));
        let six = script(d.path(), "six", "echo 外部风险卡片不能做这件事 >&2\nexit 6");
        assert_eq!(trial_run(&six, &[], &env, TRIAL_LIMIT).await, Trial::Risk);
        assert!(matches!(trial_run("/nope/rapp", &[], &env, TRIAL_LIMIT).await, Trial::NoStart(_)));
        // The environment is only what is given (T33): a program that prints its own.
        let out = d.path().join("env.txt");
        let dump = script(d.path(), "dump", &format!("env > '{}'\npwd >> '{}'", out.display(), out.display()));
        trial_run(&dump, &[], &trial_env("macos", |k| if k == "RAPP_TERM" { Some("t".into()) } else { std::env::var(k).ok() }, &json!({"RAPP_HOME": "/h"})), TRIAL_LIMIT).await;
        let seen = std::fs::read_to_string(&out).unwrap();
        assert!(seen.contains("RAPP_HOME=/h") && seen.contains("PATH=/usr/bin:/bin:/usr/sbin:/sbin") && !seen.contains("RAPP_TERM") && !seen.contains("RAPP_LOCAL"), "{seen}");
        assert!(seen.trim_end().ends_with("\n/"), "the root as its directory: {seen}");
    }
}
