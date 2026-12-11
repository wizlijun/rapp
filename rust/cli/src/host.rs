//! `rapp host …` (spec 2026-12-10-rapp-host-cli-design §6): the Host's patrol by hand. The logic is `rapp-patrol`'s; the
//! terminals come from the local IPC's `term_ls`, the reports go out as `rapp emit` sends them.

use crate::ipc::{self, Gone};
use crate::out::Out;
use rapp_patrol::config::{Config, NO_CONFIG};
use rapp_patrol::install::{self, Harness};
use rapp_patrol::tools::PROGRAM_RULE;
use rapp_patrol::round::{self, Emit, Patrol};
use rapp_patrol::summary;
use rapp_patrol::{terms, Now, Row};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CALL: Duration = Duration::from_secs(30);
/// How long the Host's name is asked of the service.
const NAME_WAIT: Duration = Duration::from_secs(2);
/// The exit code of a patrol after which the Host is to look (as bin/host's).
pub const WAKE: i32 = 10;

#[derive(Debug, PartialEq)]
pub enum What {
    Init,
    Status,
    Diff,
    Decide,
    Rules,
    Emit { key: String, text: String, level: String, force: bool },
    Patrol { dry: bool },
    Install { harness: Harness },
    Profile,
    Cron(crate::host_cron::Cmd),
}

#[derive(Debug, PartialEq, Default)]
pub struct Opts {
    pub dir: Option<PathBuf>,
    pub json: bool,
}

pub const VERBS: &str = "init、status、diff、decide、rules、emit、patrol、install、profile 或 cron";

pub fn parse(args: &[String]) -> Result<(What, Opts), String> {
    let Some((verb, rest)) = args.split_first() else { return Err(format!("要写 {VERBS}")) };
    let mut o = Opts::default();
    if verb == "cron" {
        let (cmd, dir, json) = crate::host_cron::parse(rest)?;
        return Ok((What::Cron(cmd), Opts { dir: dir.map(PathBuf::from), json }));
    }
    let (mut dry, mut force, mut level, mut harness, mut words) = (false, false, None, None, Vec::new());
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => o.json = true,
            "--dir" => o.dir = Some(it.next().ok_or("--dir 后面要写目录")?.into()),
            "--dry-run" if verb == "patrol" => dry = true,
            "--force" if verb == "emit" => force = true,
            "--level" if verb == "emit" => level = Some(it.next().ok_or("--level 后面要写 info、ask 或 clear")?.clone()),
            "--harness" if verb == "install" => harness = Some(it.next().ok_or("--harness 后面要写 AI 工具的程序名，比如 claude")?.clone()),
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            w => words.push(w.to_string()),
        }
    }
    let none = |what: What, words: &[String]| match words.first() {
        Some(w) => Err(format!("多写了：{w}")),
        None => Ok(what),
    };
    let what = match verb.as_str() {
        "init" => none(What::Init, &words)?,
        "status" => none(What::Status, &words)?,
        "diff" => none(What::Diff, &words)?,
        "decide" => none(What::Decide, &words)?,
        "rules" => none(What::Rules, &words)?,
        "patrol" => none(What::Patrol { dry }, &words)?,
        "profile" => none(What::Profile, &words)?,
        "install" => {
            let h = harness.ok_or("要写 --harness <程序名>，比如 --harness claude")?;
            let harness = Harness::parse(&h).ok_or(format!("{PROGRAM_RULE}：{h}"))?;
            none(What::Install { harness }, &words)?
        }
        "emit" => {
            let level = level.unwrap_or_else(|| "info".into());
            if !["info", "ask", "clear"].contains(&level.as_str()) {
                return Err("--level 只能是 info、ask 或 clear".into());
            }
            let mut w = words.into_iter();
            let key = w.next().ok_or("要写键和文字")?;
            if !key.chars().next().is_some_and(|c| c.is_ascii_lowercase()) || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("键只能用小写字母开头，由字母、数字、- 和 _ 组成：{key}"));
            }
            let text = w.next().unwrap_or_default();
            if text.is_empty() && level != "clear" {
                return Err("要写文字".into());
            }
            if let Some(extra) = w.next() {
                return Err(format!("多写了：{extra}"));
            }
            What::Emit { key, text, level, force }
        }
        v => return Err(format!("不认识的命令：host {v}")),
    };
    Ok((what, o))
}

/// The Host's directory: `--dir`, then `$RAPP_HOST_DIR`, then where it is run.
pub fn dir_of(given: Option<PathBuf>, env: Option<OsString>, cwd: PathBuf) -> PathBuf {
    let d = given.or_else(|| env.filter(|v| !v.is_empty()).map(PathBuf::from)).unwrap_or(cwd);
    std::path::absolute(&d).unwrap_or(d)
}

/// The terminals of this device, as `rapp term ls` has them, and whether some did not answer; the error says why not.
async fn terms_busy() -> Result<(Vec<Row>, bool), String> {
    match ipc::call(json!({"cmd": "term_ls"}), CALL).await {
        Ok(r) if r["ok"] == true => {
            if r["busy"] == true && r["terms"].as_array().is_none_or(Vec::is_empty) {
                return Err("有终端没有回应，看不清有哪些终端".into());
            }
            Ok((terms::rows_from_ls(&r), r["busy"] == true))
        }
        Ok(r) => Err(format!("没有成功：{}", crate::say::plain(r["error"].as_str().unwrap_or("")))),
        Err(Gone) => Err(crate::NOT_RUNNING.into()),
    }
}

async fn terms() -> Result<Vec<Row>, String> {
    terms_busy().await.map(|(rows, _)| rows)
}

/// Whether this device's Host component runs the patrol: then a round run here queues its reasons for it to send.
async fn component_patrols() -> bool {
    match ipc::call(json!({"cmd": "components"}), CALL).await {
        Ok(r) => r["components"].as_array().into_iter().flatten().any(|c| c["id"] == "host" && c["on"] == true && c["config"]["patrol"] == true),
        Err(Gone) => false,
    }
}

/// The Host's name when its profile has none: the Host component's `name` (`host` when its settings have none, or the
/// service does not answer).
async fn component_name() -> String {
    let named = match ipc::call(json!({"cmd": "components"}), NAME_WAIT).await {
        Ok(r) => r["components"].as_array().into_iter().flatten().find(|c| c["id"] == "host").and_then(|c| c["config"]["name"].as_str().map(String::from)),
        Err(Gone) => None,
    };
    named.filter(|n| !n.is_empty()).unwrap_or_else(|| "host".into())
}

/// Sends one report as `rapp emit` does: whether the center service has it, and what it said, as `--json` prints it.
async fn send(level: &str, key: &str, text: &str) -> (bool, String) {
    let mut c = json!({"cmd": "emit", "level": level, "text": text, "key": key});
    if let Some(s) = std::env::var("RAPP_TERM").ok().filter(|s| !s.is_empty()) {
        c["session"] = json!(s);
    }
    match ipc::call(c, CALL).await {
        Ok(r) if r["ok"] == true => {
            let sink = r["sink"] == true;
            (sink, json!({"sink": sink, "why": if sink { "queued" } else { "no_center" }}).to_string())
        }
        Ok(r) => (false, json!({"sink": false, "why": "failed", "error": r["error"]}).to_string()),
        Err(Gone) => (false, json!({"sink": false, "why": "no_service"}).to_string()),
    }
}

/// Sends `e`, once more when it was not taken; what came of it is put in.
async fn send_twice(e: &mut Emit) {
    let mut last = (false, String::new());
    for _ in 0..Emit::TRIES {
        last = send(&e.level, &e.key, &e.text).await;
        if last.0 {
            break;
        }
    }
    e.sent(last.0, last.1);
}

fn fail_of(out: Out, e: &str) -> ! {
    out.fail(if e == NO_CONFIG { "usage" } else { "failed" }, e, None)
}

fn needs_config(out: Out, dir: &Path) -> Config {
    Config::load(dir).unwrap_or_else(|e| fail_of(out, &e))
}

fn names(v: &Value) -> String {
    let s: Vec<String> = v.as_array().into_iter().flatten().map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).collect();
    if s.is_empty() {
        "无".into()
    } else {
        s.join("、")
    }
}

pub async fn run(what: What, o: Opts) {
    let out = Out { json: o.json };
    let cwd = std::env::current_dir().unwrap_or_default();
    let dir = dir_of(o.dir, std::env::var_os("RAPP_HOST_DIR"), cwd);
    match what {
        What::Init => {
            if !dir.is_dir() {
                out.fail("usage", &format!("{} 不是目录", dir.display()), None);
            }
            let rows = terms().await.unwrap_or_else(|e| out.fail("failed", &format!("没看成终端：{e}"), None));
            let name = component_name().await;
            let i = round::init(&dir, &rows, &name, chrono::Local::now().date_naive()).unwrap_or_else(|e| fail_of(out, &e));
            let mut lines = Vec::new();
            if i.config_written {
                lines.push(format!("已写出默认配置：{}", dir.join(rapp_patrol::config::FILE).display()));
            }
            lines.push(format!("已存下：{} 个终端，{} 条待定（ASK.md），{} 个规则文件", i.terms, i.decide, i.rules));
            if let Some((f, n)) = &i.imported {
                lines.push(format!("已从 {f} 导入 {n} 个汇报 key 的发送记录"));
            }
            let imported = i.imported.as_ref().map(|(f, n)| json!({"file": f, "keys": n}));
            out.ok(
                json!({"dir": dir, "config_written": i.config_written, "terms": i.terms, "decide": i.decide, "rules": i.rules, "imported": imported}),
                &lines.join("\n"),
            )
        }
        What::Status => status(out, &dir).await,
        What::Cron(cmd) => crate::host_cron::run(out, &dir, cmd).await,
        What::Diff => {
            needs_config(out, &dir);
            let rows = terms().await.unwrap_or_else(|e| out.fail("failed", &format!("没看成终端：{e}"), None));
            let v = round::view_diff(&dir, &rows).unwrap_or_else(|e| fail_of(out, &e));
            let changes = v["changes"].as_array().map(|c| c.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("；")).unwrap_or_default();
            let text = format!(
                "{} 个终端：{}\n变化：{}\n停在 blocked 或 error 的：{}\n恢复的：{}",
                v["count"],
                v["counts"].as_str().unwrap_or(""),
                if changes.is_empty() { "和上轮一样".into() } else { changes },
                names(&v["bad"]),
                names(&v["recovered"])
            );
            out.ok(v, &text)
        }
        What::Decide => {
            let v = round::view_decide(&dir).unwrap_or_else(|e| fail_of(out, &e));
            let text = format!("待定：{}\n新出现的：{}\n新答复的：{}", names(&v["pending"]), names(&v["new"]), names(&v["answered"]));
            out.ok(v, &text)
        }
        What::Rules => {
            let c = round::view_rules(&dir).unwrap_or_else(|e| fail_of(out, &e));
            let text = if c.is_empty() { "规则文件和上一轮一样".to_string() } else { c.join("\n") };
            out.ok(json!({"changes": c}), &text)
        }
        What::Emit { key, text, level, force } => {
            let now = Now::local();
            let e = round::emit_prepare(&dir, &key, &level, &text, force, &now).unwrap_or_else(|e| fail_of(out, &e));
            let Some(mut e) = e else { out.ok(json!({"sent": false}), "和上次一样，上次也送到了，没发") };
            send_twice(&mut e).await;
            let (sink, said) = sent_of(&e);
            if let Err(er) = round::emit_record(&dir, &e, sink, &said, &now) {
                // It went out all the same: not a failure, or it would be sent again.
                eprintln!("发了，但没记下（{er}）：同样的话下次还会再发");
            }
            if !sink {
                out.fail_with("not_running", &format!("没送到：{said}"), json!({"sent": true, "result": said}));
            }
            out.ok(json!({"sent": true, "result": said}), &said)
        }
        What::Patrol { dry } => {
            let p = Patrol::begin(&dir, Now::local(), "cli").unwrap_or_else(|e| fail_of(out, &e));
            if !p.has_snapshot() {
                drop(p);
                say_wake(out, "", &["还没有上一轮的快照，先运行 rapp host init".into()]);
            }
            let rows = terms_busy().await.map(|(mut rows, busy)| {
                if busy {
                    p.fill_missing(&mut rows);
                }
                rows
            });
            let queue = !dry && component_patrols().await;
            let mut r = p.round(rows);
            if !dry {
                for e in &mut r.emits {
                    send_twice(e).await;
                }
            }
            let o = p.finish(r, dry, queue).unwrap_or_else(|e| fail_of(out, &e));
            if o.wakes.is_empty() {
                out.ok(json!({"line": o.line, "wakes": o.wakes}), &o.line)
            }
            say_wake(out, &o.line, &o.wakes)
        }
        What::Profile => {
            let cfg = needs_config(out, &dir);
            let name = match cfg.profile.and_then(|p| p.name) {
                Some(n) => n,
                None => component_name().await,
            };
            let now = chrono::Local::now();
            let v = summary::build(&dir, now.date_naive(), now.timestamp().max(0) as u64, &name).unwrap_or_else(|e| fail_of(out, &e));
            let text = summary::text(&v);
            out.ok(v, &text)
        }
        What::Install { harness } => {
            let w = install::install(&dir, &harness).unwrap_or_else(|e| out.fail("failed", &e, None));
            let lines: Vec<String> = w
                .wrote
                .iter()
                .map(|p| format!("已写：{}", p.display()))
                .chain(w.removed.iter().map(|p| format!("已去掉旧工具的技能：{}", p.display())))
                .collect();
            out.ok(json!({"wrote": w.wrote, "removed": w.removed}), &lines.join("\n"))
        }
    }
}

/// What `Emit::sent` was told, read back through the record `emit_record` keeps.
fn sent_of(e: &Emit) -> (bool, String) {
    e.result().unwrap_or((false, String::new()))
}

/// Prints the line and why the Host is to look, and exits 10.
fn say_wake(out: Out, line: &str, wakes: &[String]) -> ! {
    if out.json {
        println!("{}", json!({"ok": true, "line": line, "wakes": wakes}));
    } else {
        if !line.is_empty() {
            println!("{line}");
        }
        println!("要叫醒 Host：{}", wakes.join("；"));
    }
    std::process::exit(WAKE)
}

/// The files the Host uses, by the names in use in `dir` (an old Chinese name when that is what is there).
fn files_line(c: &Config, dir: &Path) -> String {
    let f = |n: &Option<String>| c.file_name(dir, n).unwrap_or_else(|| "（不用）".into());
    format!("日志文件：{}；待定：{}；现状：{}", f(&c.files.log), f(&c.files.decide), f(&c.files.status))
}

async fn status(out: Out, dir: &Path) {
    let cfg = Config::load(dir);
    let last = round::last_round(dir);
    let wakes = round::wakes(dir);
    // Whether the component patrols: its settings, as `rapp components` has them.
    let comp = match ipc::call(json!({"cmd": "components"}), CALL).await {
        Ok(r) => r["components"].as_array().into_iter().flatten().find(|c| c["id"] == "host").cloned(),
        Err(Gone) => None,
    };
    let mut lines = vec![format!("Host 目录：{}", dir.display())];
    match &cfg {
        Ok(c) => {
            lines.push(format!("配置：{}，每 {} 分钟一轮", rapp_patrol::config::FILE, c.every_minutes));
            lines.push(files_line(c, dir));
        }
        Err(e) => lines.push(format!("配置：{e}")),
    }
    match &last {
        Some(l) if !l.line.is_empty() => lines.push(format!("上一轮：{}（{}）\n  {}", l.at, if l.who == "component" { "组件" } else { "命令" }, l.line)),
        _ => lines.push("上一轮：还没有".into()),
    }
    if let Some(e) = last.as_ref().and_then(|l| l.last_error.as_ref()) {
        lines.push(format!("上一轮的错误：{e}"));
    }
    lines.push(if wakes.is_empty() { "排着的叫醒：无".into() } else { format!("排着的叫醒：{}", wakes.join("；")) });
    let patrol_on = comp.as_ref().map(|c| c["on"] == true && c["config"]["patrol"] == true);
    lines.push(match (&comp, patrol_on) {
        (None, _) => "组件巡检：看不到（本机的 rApp 服务没有在运行，或没有 Host 组件）".into(),
        (Some(_), Some(true)) => "组件巡检：开着".into(),
        (Some(c), _) if c["on"] != true => "组件巡检：没开（Host 组件关着）".into(),
        _ => "组件巡检：没开（Host 组件的设置里没有 \"patrol\": true）".into(),
    });
    let v = json!({
        "dir": dir,
        "config_ok": cfg.is_ok(),
        "config_error": cfg.as_ref().err(),
        "log": cfg.as_ref().ok().and_then(|c| c.files.log.clone()),
        "every_minutes": cfg.as_ref().ok().map(|c| c.every_minutes),
        "last": last.as_ref().map(|l| json!({"at": l.at, "epoch": l.epoch, "who": l.who, "line": l.line, "error": l.last_error})),
        "wakes": wakes,
        "component_patrol": patrol_on,
    });
    out.ok(v, &lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, Opts), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn parse_commands() {
        assert_eq!(p("init").unwrap().0, What::Init);
        assert_eq!(p("status --json").unwrap(), (What::Status, Opts { dir: None, json: true }));
        assert_eq!(p("diff --dir /h").unwrap().1.dir, Some(PathBuf::from("/h")));
        assert_eq!(p("patrol --dry-run").unwrap().0, What::Patrol { dry: true });
        let h = |s: &str| What::Install { harness: Harness::parse(s).unwrap() };
        assert_eq!(p("install --harness codex").unwrap().0, h("codex"));
        assert_eq!(p("install --harness agy").unwrap().0, h("agy"));
        assert_eq!(p("install --harness gemini").unwrap().0, h("gemini"), "one the table does not have");
        assert_eq!(p("profile").unwrap().0, What::Profile);
        assert_eq!(p("profile --json --dir x").unwrap(), (What::Profile, Opts { dir: Some(PathBuf::from("x")), json: true }));
        assert_eq!(
            p("emit decide-7 问题 --level ask --force").unwrap().0,
            What::Emit { key: "decide-7".into(), text: "问题".into(), level: "ask".into(), force: true }
        );
        assert_eq!(p("emit decide-7 --level clear").unwrap().0, What::Emit { key: "decide-7".into(), text: String::new(), level: "clear".into(), force: false });
        for (bad, why) in [
            ("", "要写"),
            ("zq", "不认识的命令"),
            ("install", "--harness"),
            ("install --harness x;rm", "程序名只能用字母"),
            ("install --harness -x", "程序名只能用字母"),
            ("patrol --force", "不认识的选项"),
            ("diff x", "多写了"),
            ("profile zq", "多写了"),
            ("emit Key t", "键只能"),
            ("emit k", "要写文字"),
            ("emit k t --level done", "--level 只能"),
            ("status --dir", "--dir 后面"),
        ] {
            let e = p(bad).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }

    #[test]
    fn status_prints_the_files_in_use() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        std::fs::write(dir.join("rapp-host.json"), "{}").unwrap();
        std::fs::write(dir.join("现状.md"), "").unwrap();
        std::fs::write(dir.join("等你定.md"), "").unwrap();
        let c = Config::load(dir).unwrap();
        let l = files_line(&c, dir);
        assert!(l.contains("现状.md") && l.contains("等你定.md"), "{l}");
        assert!(!l.contains("STATUS.md") && !l.contains("ASK.md"), "{l}");
    }

    #[test]
    fn dir_order() {
        let cwd = std::env::temp_dir();
        let (a, b) = if cfg!(windows) { (r"C:\a", r"C:\b") } else { ("/a", "/b") };
        assert_eq!(dir_of(Some(a.into()), Some(b.into()), cwd.clone()), PathBuf::from(a));
        assert_eq!(dir_of(None, Some(b.into()), cwd.clone()), PathBuf::from(b));
        assert_eq!(dir_of(None, Some("".into()), cwd.clone()), cwd);
        assert!(dir_of(Some("rel".into()), None, cwd).is_absolute());
    }

    #[test]
    fn the_usage_has_the_host_lines() {
        for w in ["rapp host init", "rapp host patrol", "rapp host install --harness <程序名>", "rapp host emit", "rapp host profile", "rapp host cron list", "rapp host cron add", "rapp host cron runs"] {
            assert!(crate::args::USAGE.contains(w), "{w}");
        }
    }
}
