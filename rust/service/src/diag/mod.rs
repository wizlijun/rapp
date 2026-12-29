//! 主机资源诊断 (resource-diag spec 2026-12-13): on a busy or full Mac, a terminal is opened running the user's own AI
//! tool on `<data root>/diag/<run>/TASK.md`; the tool writes `plans.json` there; a person picks one plan, and only the one
//! kind rApp knows (`pause_host_cron`) is carried out, each time recorded in `<data root>/local/diag-log.jsonl`. rApp calls
//! no AI itself. `diag` on the local IPC (`ipc.rs`), `Op::Diag` from a key-trusted device (`peer.rs`), through the hub for
//! phones and tablets. Nothing the person wrote (the prompt) goes to the log.

mod plans;
#[cfg(test)]
mod tests;

pub use plans::{apply_at, log_at, show_at, Ask};

use crate::forward::{admit, Caller};
use crate::host::settings::{fail, Said};
use crate::state::{Peer, State};
use anyhow::Result;
use chrono::{DateTime, Local};
use plans::Jobs;
use rapp_net::line::{err, write_json};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use rapp_patrol::tools::{self, TOOLS};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// `start` anywhere but macOS (first version: spec §12).
pub const NOT_SUPPORTED: &str = "not_supported";
/// No AI tool asked for, set for the Host or found.
pub const NO_TOOL: &str = "no_tool";
/// The service has no data root (the testkit, prelogin).
pub const NO_DATA: &str = "这台设备没有数据目录";
/// [`NO_DATA`]'s code.
pub const NO_DATA_CODE: &str = "diag_no_data";
/// The start of the terminal's name: `资源诊断 <run>` (one still open from before must not take the name: `name taken`).
pub const TERM_NAME: &str = "资源诊断";
/// The first words of a Host's start command that only start another program: the AI tool is not one of them.
pub const WRAPPERS: &[&str] = &["env", "sh", "bash", "zsh", "fish", "npx", "bunx", "pnpx", "node", "python", "python3", "uv", "uvx", "sudo"];
/// Under the data root.
pub const DIR: &str = "diag";
pub const PROMPT_FILE: &str = "PROMPT.md";
pub const TASK_FILE: &str = "TASK.md";
pub const PLANS_FILE: &str = "plans.json";
/// Ours, beside the tool's: when the run began, with which tool, in which terminal.
pub const RUN_FILE: &str = "run.json";
/// Under the data root's `local/`.
pub const LOG_FILE: &str = "diag-log.jsonl";
/// The longest prompt kept, in bytes.
pub const PROMPT_MAX: usize = 32 * 1024;
/// How long another device has for `start` (it opens a terminal: rapp-conn dial.rs waits 100 s for it) and for the rest.
pub const START_WAIT: Duration = Duration::from_secs(110);
pub const WAIT: Duration = Duration::from_secs(30);
const ACTS: &str = "act 只能是 start、show、apply、log、prompt_get 或 prompt_set";
/// [`ACTS`]'s code.
const ACTS_CODE: &str = "diag_bad_act";

/// The prompt until the user writes another (spec §4).
pub const DEFAULT_PROMPT: &str = "\
# 找出这台电脑为什么忙

这台电脑的 CPU、内存或磁盘最近很紧张。请你查清楚：

1. CPU：现在和最近是谁占得最多（程序名、占多少、跑了多久），为什么会这样。
2. 内存：谁占得多；内存压力高不高，有没有在用交换区。
3. 磁盘：哪块盘快满了；哪些目录最大（缓存、日志、编译产物、下载、虚拟机和容器镜像等）。
4. 哪里能省：哪些程序可以少跑、晚点跑或者不跑，哪些文件可以清掉，清掉以后会怎样。
5. 整理成几个方案：每个方案写清楚做什么、为什么、做了会怎样。重要的放前面。

只用只读的命令查看，比如 top -l 1 -o cpu、ps aux、vm_stat、memory_pressure、df -h、du -sh。查不到的就写查不到，不要猜。
";

/// The prompt until the user writes another, on a Linux machine (Linux alignment check #7): Linux's own commands.
pub const LINUX_PROMPT: &str = "\
# 找出这台电脑为什么忙

这台电脑的 CPU、内存或磁盘最近很紧张。请你查清楚：

1. CPU：现在和最近是谁占得最多（程序名、占多少、跑了多久），为什么会这样。
2. 内存：谁占得多；内存压力高不高，有没有在用交换区。
3. 磁盘：哪块盘快满了；哪些目录最大（缓存、日志、编译产物、下载、虚拟机和容器镜像等）。
4. 哪里能省：哪些程序可以少跑、晚点跑或者不跑，哪些文件可以清掉，清掉以后会怎样。
5. 整理成几个方案：每个方案写清楚做什么、为什么、做了会怎样。重要的放前面。

这是一台 Linux。只用只读的命令查看，比如 top -bn1 -o %CPU、ps aux --sort=-%cpu、free -h、vmstat 1 5、cat /proc/pressure/cpu /proc/pressure/memory /proc/pressure/io（没有这些文件就跳过）、df -h、du -sh、journalctl --disk-usage。查不到的就写查不到，不要猜。
";

/// The default prompt of a Linux machine (`linux`) or a Mac.
pub fn prompt_for(linux: bool) -> &'static str {
    if linux {
        LINUX_PROMPT
    } else {
        DEFAULT_PROMPT
    }
}

/// The default prompt here.
pub fn default_prompt() -> &'static str {
    prompt_for(cfg!(target_os = "linux"))
}

/// Where 「找原因」 opens a terminal: macOS, and Linux since 2026-12-29 (Linux alignment check #7).
pub const SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "linux"));

// ---- the prompt ----

fn prompt_path(root: &Path) -> PathBuf {
    root.join(DIR).join(PROMPT_FILE)
}

/// The terminal of run `run`: `run` has no ':' or '.', so `session_name` keeps it as it is.
pub fn term_name(run: &str) -> String {
    format!("{TERM_NAME} {run}")
}

/// The prompt now: the file's, the default while there is none, it is empty or it is not a plain file.
fn prompt_text(root: &Path) -> String {
    plans::read_plain(&prompt_path(root), PROMPT_MAX as u64)
        .ok()
        .flatten()
        .and_then(|b| String::from_utf8(b).ok())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| default_prompt().into())
}

/// `prompt_get`: `{text, path, default}`, `default` whether the text is the default one.
pub fn prompt_get(root: &Path) -> Value {
    let text = prompt_text(root);
    json!({"ok": true, "default": text == default_prompt(), "text": text, "path": prompt_path(root)})
}

/// `prompt_set`: `text` written (empty: the default again); `{text, default}` as it is now.
pub fn prompt_set(root: &Path, text: &str) -> Value {
    if text.len() > PROMPT_MAX {
        return fail("diag_prompt_too_long", json!({"kb": PROMPT_MAX / 1024}), "提示词太长了（最多 32 KB）");
    }
    let text = if text.trim().is_empty() { default_prompt() } else { text };
    if let Err(e) = write_prompt(root, text) {
        return fail("diag_prompt_not_written", json!({"error": e}), &format!("提示词没写进去：{e}"));
    }
    json!({"ok": true, "default": text == default_prompt(), "text": text, "path": prompt_path(root)})
}

fn write_prompt(root: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(root.join(DIR)).map_err(|e| e.to_string())?;
    rapp_patrol::store::write_atomic(&prompt_path(root), text.as_bytes())
}

// ---- the AI tool ----

/// The AI tool to run (spec §3): the one asked for, else the first word of the Host's start command (not a [`WRAPPERS`]
/// one), else the first of the table that `found` finds. Its program's name only: none of the Host's options (an analysis asks the person as usual).
pub fn choose_tool(asked: Option<&str>, host_start: &[String], found: impl Fn(&str) -> bool) -> Result<String, Said> {
    if let Some(a) = asked.map(str::trim).filter(|a| !a.is_empty()) {
        return match tools::valid_program(a) {
            true if no_first_line(a) => Err(Said::coded(NO_FIRST_LINE_CODE, json!({}), NO_FIRST_LINE)),
            true => Ok(a.to_string()),
            false => Err(Said::coded("diag_bad_tool", json!({"tool": format!("{a:?}")}), format!("工具名不对：{a:?}；{}", tools::PROGRAM_RULE))),
        };
    }
    let wrapper = |p: &str| WRAPPERS.iter().any(|w| p.eq_ignore_ascii_case(w));
    if let Some(p) = host_start.first().map(|p| rapp_term::pty::fg::prog_name(p)).filter(|p| tools::valid_program(p) && !wrapper(p) && !no_first_line(p)) {
        return Ok(p);
    }
    TOOLS.iter().map(|t| t.program).filter(|p| !no_first_line(p)).find(|p| found(p)).map(String::from).ok_or_else(|| NO_TOOL.into())
}

/// dsh-tui (0.3.0-rc.3) takes no first line to start on: an analysis runs on another tool.
fn no_first_line(program: &str) -> bool {
    program.eq_ignore_ascii_case("dsh-tui")
}

/// Why dsh-tui, asked for by name, does not run an analysis.
pub const NO_FIRST_LINE: &str = "dsh-tui 不能带第一句话启动，诊断请换一个工具（claude、codex、opencode、agy）";
/// [`NO_FIRST_LINE`]'s code.
pub const NO_FIRST_LINE_CODE: &str = "diag_no_first_line";
/// The command line for `tool` with the one line it starts on (spec §3).
pub fn argv_for(tool: &str, line: &str) -> Vec<String> {
    let mut v = vec![tool.to_string()];
    match tool.to_ascii_lowercase().as_str() {
        "opencode" => v.push("--prompt".into()),
        "agy" => v.push("--prompt-interactive".into()),
        _ => {}
    }
    v.push(line.into());
    v
}

/// The line the tool starts on.
pub fn first_line(task: &Path) -> String {
    format!("读 {}，照它做", task.display())
}

// ---- TASK.md ----

/// rApp's part of `TASK.md` (spec §5), for the run in `dir`: the load now (a `load` reply), the Host's jobs, the format of
/// `plans.json` and the rules.
pub fn section(dir: &Path, load: &Value, jobs: &Jobs) -> String {
    let reading = match load["ok"] == true {
        true => {
            let mut l = load.clone();
            if let Some(o) = l.as_object_mut() {
                o.remove("ok");
            }
            format!("这台电脑的余力（和 `rapp load --json` 同一份）：\n\n```json\n{}\n```", serde_json::to_string_pretty(&l).unwrap_or_default())
        }
        false => format!("rApp 这次没读到余力（{}），请你自己查。", load["error"].as_str().unwrap_or("不知道为什么")),
    };
    let cron = match jobs {
        None => "没有（这台电脑上没有 Host）。".to_string(),
        Some(Err(e)) => format!("读不了（{e}）。不要写 `pause_host_cron` 的方案。"),
        Some(Ok(f)) if f.jobs.is_empty() => "没有（Host 还没有定时任务）。".to_string(),
        Some(Ok(f)) => f
            .jobs
            .iter()
            .map(|j| {
                let name = if j.name.is_empty() { String::new() } else { format!("「{}」", j.name) };
                let on = if j.enabled { "开着" } else { "停着" };
                format!("- `{}`{name}：{}，{}，{on}", j.id, j.when(), j.what())
            })
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let plans = dir.join(PLANS_FILE);
    format!(
        "---

## rApp 补的一节（每次诊断自动生成）

### 现在的读数

{reading}

### Host 的定时任务

{cron}

### 交付格式

把方案写进这个文件（只写这一个文件）：

    {plans}

样子：

```json
{{
  \"summary\": \"一句话：为什么忙、为什么满\",
  \"plans\": [
    {{\"title\": \"暂停 Host 的每小时备份\", \"why\": \"备份每小时压缩一次整个目录，CPU 满一刻钟\", \"effect\": \"备份停掉，要用时到 Host 设置里打开\", \"kind\": \"pause_host_cron\", \"jobs\": [\"backup\"]}},
    {{\"title\": \"清掉 Xcode 的 DerivedData\", \"why\": \"占了 80 GB\", \"effect\": \"下次编译慢一些\", \"kind\": \"advice\", \"steps\": \"rm -rf ~/Library/Developer/Xcode/DerivedData\"}}
  ]
}}
```

- 最多 8 个方案，重要的放前面。每个方案都要有 `title`（标题，80 字以内）、`why`（原因）、`effect`（做了会怎样）和 `kind`。
- `kind` 只有两种：`pause_host_cron`（`jobs` 写要停的任务 id，1 到 20 个，只能是上面列出来的）和 `advice`（`steps` 写清楚人怎么做）。
- 文件要是合法的 JSON，不超过 256 KB。

### rApp 能替你做的只有一种

`pause_host_cron`：用户确认以后，rApp 暂停 Host 的这几条定时任务。别的做法（关掉某个程序、清缓存、让别的应用少干活）都写成 `advice`，写清楚人怎么做；rApp 不会执行。

### 规矩

- 只分析，只写上面那一个文件。
- 不要自己改系统，不要停进程，不要删文件，不要运行 `rapp host cron`，不要运行 `rapp diag apply`。
- 写完说一句「方案写好了」。
",
        plans = plans.display()
    )
}

/// Why no run was made: a thousand this second.
const TOO_MANY: &str = "这一秒的诊断太多了";

/// A new run in `diag` named for `base` (`-2`… after it when that second has one already).
fn new_run(diag: &Path, base: &str) -> Result<(String, PathBuf), String> {
    std::fs::create_dir_all(diag).map_err(|e| e.to_string())?;
    for k in 1..=999 {
        let run = if k == 1 { base.to_string() } else { format!("{base}-{k}") };
        let dir = diag.join(&run);
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok((run, dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(TOO_MANY.into())
}

/// The run's folder with `TASK.md` (the prompt, the default one written first while there is none, then `section` for the
/// folder) and `run.json`: its name and folder.
pub fn prepare(root: &Path, now: DateTime<Local>, tool: &str, section: impl FnOnce(&Path) -> String) -> Result<(String, PathBuf), String> {
    if !prompt_path(root).exists() {
        write_prompt(root, default_prompt())?;
    }
    let prompt = prompt_text(root);
    let (run, dir) = new_run(&root.join(DIR), &now.format("%Y%m%d-%H%M%S").to_string())?;
    let task = format!("{}\n\n{}", prompt.trim_end(), section(&dir));
    let wrote = rapp_patrol::store::write_atomic(&dir.join(TASK_FILE), task.as_bytes())
        .and_then(|_| write_meta(&dir, &json!({"at": now.timestamp_millis(), "tool": tool, "term": null})));
    if let Err(e) = wrote {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok((run, dir))
}

fn write_meta(dir: &Path, v: &Value) -> Result<(), String> {
    rapp_patrol::store::write_atomic(&dir.join(RUN_FILE), v.to_string().as_bytes())
}

// ---- start ----

/// 「诊断的文件夹没建成：…」: [`TOO_MANY`] has a code of its own, the rest are the system's words.
fn dir_failed(why: &str) -> Value {
    let say = format!("诊断的文件夹没建成：{why}");
    match why == TOO_MANY {
        true => fail("diag_too_many", json!({}), &say),
        false => fail("diag_dir_failed", json!({"error": why}), &say),
    }
}

/// `start` (spec §2): `{ok, run, term, name, tool, dir}`, `name` the terminal's. `supported`: whether this system has it
/// ([`SUPPORTED`]).
pub async fn start(state: &Arc<State>, asked: Option<&str>, supported: bool) -> Value {
    if !supported {
        return err(NOT_SUPPORTED);
    }
    let Some(root) = state.own_name.data_root().map(Path::to_path_buf) else { return fail(NO_DATA_CODE, json!({}), NO_DATA) };
    let home = rapp_net::config::user_home().unwrap_or_default();
    let host_start = crate::host::settings::host_start(state);
    let tool = match choose_tool(asked, &host_start, |p| crate::ai_usage::config::on_path(p, &home)) {
        Ok(t) => t,
        Err(e) => return e.err(),
    };
    let load = crate::load::serve::reply(state, false, false);
    let host = crate::host::settings::host_dir(state);
    let (t, now) = (tool.clone(), Local::now());
    let made = tokio::task::spawn_blocking(move || {
        let jobs = plans::jobs_of(host.as_deref());
        prepare(&root, now, &t, |dir| section(dir, &load, &jobs))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    let (run, dir) = match made {
        Ok(x) => x,
        Err(e) => return dir_failed(&e),
    };
    let argv = argv_for(&tool, &first_line(&dir.join(TASK_FILE)));
    // As a person's: no caller (spec §3).
    let name = term_name(&run);
    let cmd = json!({"cmd": "term_open_cmd", "name": name, "cwd": dir, "argv": argv});
    let opened = crate::term_cmd::handle(state, &cmd, None, std::future::pending()).await;
    if opened["ok"] != true {
        // No run that waits for plans nobody writes.
        let _ = std::fs::remove_dir_all(&dir);
        let mut v = match opened["error"].as_str() {
            Some(e) => {
                let mut v = err(e);
                if let Some(c) = opened["code"].as_str() {
                    (v["code"], v["args"]) = (json!(c), opened["args"].clone());
                }
                v
            }
            None => fail("diag_term_failed", json!({}), "终端没开成"),
        };
        v["tool"] = json!(tool);
        return v;
    }
    let term = opened["term"].clone();
    if let Ok(Some(b)) = plans::read_plain(&dir.join(RUN_FILE), plans::META_BYTES) {
        if let Ok(mut meta) = serde_json::from_slice::<Value>(&b) {
            meta["term"] = term.clone();
            let _ = write_meta(&dir, &meta);
        }
    }
    json!({"ok": true, "run": run, "term": term, "name": name, "tool": tool, "dir": dir})
}

// ---- requests ----

/// The answer to `op` for `by` (`{via, device?, name?}`); every answer has the `act`.
pub async fn answer(state: &Arc<State>, op: Op, by: Value) -> Value {
    let Op::Diag { act, run, plan, sig, tool, text, .. } = op else { return err("unknown op") };
    let root = state.own_name.data_root().map(Path::to_path_buf);
    let host = crate::host::settings::host_dir(state);
    let approved = crate::host::cron::approved_path(state);
    let blocking = |f: Box<dyn FnOnce(&Path) -> Value + Send>| async move {
        let Some(root) = root else { return fail(NO_DATA_CODE, json!({}), NO_DATA) };
        tokio::task::spawn_blocking(move || f(&root)).await.unwrap_or_else(|e| err(&e.to_string()))
    };
    let mut out = match act.as_str() {
        "start" => start(state, tool.as_deref(), SUPPORTED).await,
        "show" => blocking(Box::new(move |root| show_at(root, host.as_deref(), run.as_deref()).unwrap_or_else(|e| e.err()))).await,
        "apply" => {
            let ask = Ask { run: run.unwrap_or_default(), plan: plan.unwrap_or(0), sig: sig.unwrap_or_default() };
            let by = by.clone();
            blocking(Box::new(move |root| apply_at(root, host.as_deref(), approved.as_deref(), &ask, by, chrono::Utc::now().timestamp_millis()))).await
        }
        "log" => blocking(Box::new(|root| json!({"ok": true, "records": log_at(root)}))).await,
        "prompt_get" => blocking(Box::new(prompt_get)).await,
        "prompt_set" => {
            let text = text.unwrap_or_default();
            blocking(Box::new(move |root| prompt_set(root, &text))).await
        }
        _ => fail(ACTS_CODE, json!({}), ACTS),
    };
    out["act"] = json!(act);
    // What changes something, and what opens a terminal; never what was written.
    if matches!(act.as_str(), "start" | "apply" | "prompt_set") {
        let mut fields = json!({"act": act, "ok": out["ok"] == true, "by": by});
        if act == "start" {
            fields["tool"] = out["tool"].clone();
        }
        if act == "apply" {
            (fields["run"], fields["plan"]) = (out["record"]["run"].clone(), out["record"]["plan"].clone());
        }
        if out["ok"] != true {
            fields["error"] = out["error"].clone();
        }
        state.log.event(if out["ok"] == true { Lvl::Info } else { Lvl::Warn }, "diag", fields);
    }
    out
}

/// How a person asked on the local IPC: `app` or `cli`, `cli` when it does not say.
pub fn via_of(cmd: &Value) -> &'static str {
    match cmd["via"].as_str() {
        Some("app") => "app",
        _ => "cli",
    }
}

/// The request of an IPC command `{"cmd":"diag","act",…}`: its own fields, `via` as [`via_of`] reads it.
pub fn op_of(cmd: &Value) -> Result<Op, String> {
    let mut v = cmd.clone();
    v["op"] = json!("diag");
    v["via"] = json!(via_of(cmd));
    match serde_json::from_value(v) {
        Ok(op @ Op::Diag { .. }) => Ok(op),
        _ => Err("bad request".into()),
    }
}

/// How long another device has for `op`.
pub fn wait_for(op: &Op) -> Duration {
    match op {
        Op::Diag { act, .. } if act == "start" => START_WAIT,
        _ => WAIT,
    }
}

/// The local IPC's, for this device.
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    match op_of(cmd) {
        Ok(op) => answer(state, op, json!({"via": via_of(cmd)})).await,
        Err(e) => err(&e),
    }
}

/// Who another device is, for the record.
fn by_remote(peer: &Peer) -> Value {
    let mut by = json!({"via": "remote"});
    if let Some(id) = &peer.id {
        by["device"] = json!(id);
    }
    if let Some(n) = &peer.name {
        by["name"] = json!(n);
    }
    by
}

/// Whether `peer` may ask at all: a key-trusted device only, as for the Host's settings.
pub(crate) fn admitted(peer: &Peer) -> Result<(), &'static str> {
    admit(&Caller { fp: peer.fp.as_ref(), server: false }, true).map(|_| ()).map_err(|d| d.as_str())
}

/// From another device.
pub async fn request(state: &Arc<State>, mut s: rapp_conn::Pipe, peer: &Peer, op: Op) -> Result<()> {
    let r = match admitted(peer) {
        Ok(()) => answer(state, op, by_remote(peer)).await,
        Err(d) => {
            let act = match &op {
                Op::Diag { act, .. } => act.clone(),
                _ => String::new(),
            };
            state.log.event(Lvl::Warn, "diag_refused", crate::sharing::By::Remote(peer).fields(json!({"act": act, "reason": d})));
            err(d)
        }
    };
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    Ok(())
}
