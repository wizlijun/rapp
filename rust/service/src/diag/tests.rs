use super::plans::{parse, pause, sig, valid_run};
use super::*;
use crate::host::cron::Approved;
use crate::term_cmd::tests::{dev, CHILD, ID};
use rapp_patrol::cron::{self, CronFile, Job, Patch, Payload, Schedule, Who};

const T: i64 = 1_800_000_000_000;
const RUN: &str = "20261213-101500";

fn job(id: &str, name: &str) -> Job {
    Job::line(id, name, Schedule::Every { every: "1h".into() }, "看看")
}

/// A data root and a Host directory of their own, with `jobs` (all on) as the Host added them, and `run` with no plans yet.
struct Rig {
    _t: tempfile::TempDir,
    root: PathBuf,
    host: PathBuf,
    ap: PathBuf,
}

fn rig(jobs: &[Job]) -> Rig {
    let t = tempfile::tempdir().unwrap();
    let (root, host) = (t.path().join("root"), t.path().join("host"));
    let ap = rapp_net::config::local(&root).join(crate::host::cron::APPROVED);
    std::fs::create_dir_all(root.join(DIR).join(RUN)).unwrap();
    std::fs::create_dir_all(&host).unwrap();
    cron::change(&host, None, |f| {
        for j in jobs {
            f.add(j.clone(), Who::Host, T - 1000)?;
        }
        Ok(())
    })
    .unwrap();
    Rig { _t: t, root, host, ap }
}

impl Rig {
    fn plans(&self, run: &str, v: Value) {
        std::fs::create_dir_all(self.root.join(DIR).join(run)).unwrap();
        std::fs::write(self.root.join(DIR).join(run).join(PLANS_FILE), v.to_string()).unwrap();
    }
    fn show(&self, run: Option<&str>) -> Value {
        show_at(&self.root, Some(&self.host), run).unwrap()
    }
    fn apply(&self, plan: u64, sig: &str) -> Value {
        let ask = Ask { run: RUN.into(), plan, sig: sig.into() };
        apply_at(&self.root, Some(&self.host), Some(&self.ap), &ask, json!({"via": "cli"}), T)
    }
    /// The sig `show` gives plan `n`.
    fn sig(&self, n: u64) -> String {
        self.show(Some(RUN))["plans"][n as usize - 1]["sig"].as_str().unwrap_or_default().to_string()
    }
    fn file(&self) -> CronFile {
        cron::load(&self.host).unwrap().0
    }
    fn edits(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.host.join(cron::EDITS)).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

fn pause_plan(title: &str, jobs: Value) -> Value {
    json!({"title": title, "why": "w", "effect": "e", "kind": "pause_host_cron", "jobs": jobs})
}

fn ok_jobs(jobs: &[Job]) -> plans::Jobs {
    let mut f = CronFile::default();
    for j in jobs {
        f.add(j.clone(), Who::Host, T).unwrap();
    }
    Some(Ok(f))
}

// ---- plans.json (§6) ----

#[test]
fn a_file_that_cannot_be_read_says_why() {
    let jobs = ok_jobs(&[]);
    let big = format!("{{\"plans\": [], \"summary\": \"{}\"}}", "x".repeat(256 * 1024));
    assert!(parse(RUN, big.as_bytes(), &jobs).unwrap_err().contains("256 KB"));
    assert!(parse(RUN, b"{not json", &jobs).unwrap_err().contains("不是合法的 JSON"));
    assert_eq!(parse(RUN, b"{\"summary\": \"s\"}", &jobs).unwrap_err(), "plans.json 里没有 plans 列表");
    assert_eq!(parse(RUN, b"[1]", &jobs).unwrap_err(), "plans.json 里没有 plans 列表");
}

#[test]
fn plans_are_trimmed_cut_and_counted() {
    let mut list: Vec<Value> = vec![json!({"why": "没有标题"}), json!("not an object")];
    list.push(json!({"title": format!("  {}  ", "题".repeat(100)), "why": "w".repeat(700), "effect": " e ", "kind": "advice", "steps": "  rm -rf x  "}));
    for i in 0..10 {
        list.push(json!({"title": format!("t{i}"), "kind": "advice"}));
    }
    let v = json!({"summary": format!(" {} ", "s".repeat(400)), "plans": list});
    let (summary, plans) = parse(RUN, v.to_string().as_bytes(), &ok_jobs(&[])).unwrap();
    assert_eq!(summary.chars().count(), 300);
    // The first 8 of the file, of which 2 have no title.
    assert_eq!(plans.len(), 6);
    assert_eq!(plans.iter().map(|p| p.n).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
    let p = &plans[0];
    assert_eq!((p.title.chars().count(), p.why.chars().count(), p.effect.as_str(), p.steps.as_str()), (80, 600, "e", "rm -rf x"));
    assert!(!p.runnable && p.sig.is_none() && p.note.is_none());
    assert_eq!(plans[5].title, "t4");
}

#[test]
fn a_kind_rapp_does_not_know_is_advice() {
    let v = json!({"plans": [{"title": "关掉 Chrome", "kind": "kill_process", "steps": "退出 Chrome"}, {"title": "无", "steps": "s"}]});
    let (_, plans) = parse(RUN, v.to_string().as_bytes(), &ok_jobs(&[])).unwrap();
    for p in &plans {
        assert_eq!((p.kind.as_str(), p.runnable, p.note.as_deref()), ("advice", false, Some(plans::NOT_OURS)));
    }
    assert_eq!(plans[0].json()["steps"], "退出 Chrome");
    assert!(plans[0].json().get("jobs").is_none());
}

#[test]
fn a_pause_runs_only_when_every_job_is_there() {
    let jobs = [job("backup", "每小时备份"), job("report", "日报")];
    let mut on = ok_jobs(&jobs);
    if let Some(Ok(f)) = on.as_mut() {
        f.edit("report", Patch { enabled: Some(false), ..Patch::default() }, Who::Host, T).unwrap();
    }
    let read = |given: Value, jobs: &plans::Jobs| {
        let v = json!({"plans": [pause_plan("停", given)]});
        parse(RUN, v.to_string().as_bytes(), jobs).unwrap().1.remove(0)
    };
    let note = |given: Value, jobs: &plans::Jobs| {
        let p = read(given, jobs);
        assert!(!p.runnable && p.sig.is_none(), "{p:?}");
        p.note.unwrap()
    };
    assert_eq!(note(json!([]), &on), "要停的任务要写 1 到 20 个 id");
    assert_eq!(note(json!("backup"), &on), "要停的任务要写 1 到 20 个 id");
    let many: Vec<String> = (0..21).map(|i| format!("j{i}")).collect();
    assert_eq!(note(json!(many), &on), "要停的任务要写 1 到 20 个 id");
    assert_eq!(note(json!(["backup", "Bad Id"]), &on), "任务 id 不对：\"Bad Id\"");
    assert_eq!(note(json!(["backup", 3]), &on), "任务 id 不对：\"\"");
    assert_eq!(note(json!(["backup", "nope"]), &on), "Host 没有这条定时任务：nope");
    assert_eq!(note(json!(["backup"]), &None), plans::NO_HOST);
    assert!(note(json!(["backup"]), &Some(Err("坏了".into()))).contains("坏了"));
    assert_eq!(note(json!(["report"]), &on), plans::ALL_STOPPED);
    let p = read(json!(["backup", "report"]), &on);
    assert!(p.runnable);
    assert_eq!(p.sig.as_deref(), Some(sig(RUN, 1, "pause_host_cron", &["backup".into(), "report".into()]).as_str()));
    assert_eq!(p.note.as_deref(), Some("已经停着的会跳过：report"));
    let j = p.json();
    assert_eq!(j["jobs"], json!(["backup", "report"]));
    assert_eq!(j["detail"][0], json!({"id": "backup", "name": "每小时备份", "when": "每 1 小时", "on": true}));
    assert_eq!(j["detail"][1]["on"], false);
}

#[test]
fn the_sig_is_16_hex_digits_of_what_is_done() {
    let jobs = ["a".to_string(), "b".to_string()];
    let s = sig(RUN, 1, "pause_host_cron", &jobs);
    assert_eq!(s.len(), 16);
    assert!(s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    assert_eq!(s, sig(RUN, 1, "pause_host_cron", &jobs));
    assert_ne!(s, sig("20261213-101501", 1, "pause_host_cron", &jobs));
    assert_ne!(s, sig(RUN, 2, "pause_host_cron", &jobs));
    assert_ne!(s, sig(RUN, 1, "pause_host_cron", &jobs[..1]));
}

#[test]
fn runs_are_named_by_the_second() {
    for ok in [RUN, "20261213-101500-2", "20261213-101500-999"] {
        assert!(valid_run(ok), "{ok}");
    }
    for bad in ["", "..", "20261213", "20261213-1015", "20261213-101500x", "20261213-101500-", "20261213-101500-1000", "../20261213-101500", "2026121a-101500"] {
        assert!(!valid_run(bad), "{bad}");
    }
}

// ---- show ----

#[test]
fn show_says_none_waiting_bad_or_ready() {
    let r = rig(&[job("backup", "备份")]);
    std::fs::remove_dir_all(r.root.join(DIR)).unwrap();
    assert_eq!(r.show(None), json!({"ok": true, "state": "none", "plans": []}));
    std::fs::create_dir_all(r.root.join(DIR).join(RUN)).unwrap();
    std::fs::write(r.root.join(DIR).join(RUN).join(RUN_FILE), json!({"at": T, "tool": "claude", "term": CHILD}).to_string()).unwrap();
    let v = r.show(None);
    assert_eq!((v["state"].as_str(), v["run"].as_str(), v["tool"].as_str(), v["term"].as_str(), v["at"].as_i64()), (Some("waiting"), Some(RUN), Some("claude"), Some(CHILD), Some(T)));
    assert_eq!(v["dir"], json!(r.root.join(DIR).join(RUN)));
    std::fs::write(r.root.join(DIR).join(RUN).join(PLANS_FILE), "{").unwrap();
    let v = r.show(None);
    assert_eq!(v["state"], "bad");
    assert!(v["why"].as_str().unwrap().contains("不是合法的 JSON"));
    r.plans(RUN, json!({"summary": "备份太勤", "plans": [pause_plan("停备份", json!(["backup"]))]}));
    let v = r.show(None);
    assert_eq!((v["state"].as_str(), v["summary"].as_str()), (Some("ready"), Some("备份太勤")));
    assert_eq!(v["plans"][0]["runnable"], true);
    // The newest without one; another by its name; one that is not there.
    r.plans("20261213-101500-2", json!({"plans": []}));
    r.plans("20261212-235959", json!({"plans": []}));
    assert_eq!(r.show(None)["run"], "20261213-101500-2");
    assert_eq!(r.show(Some(RUN))["run"], RUN);
    assert_eq!(show_at(&r.root, Some(&r.host), Some("20261213-000000")).unwrap_err(), "没有这次诊断：20261213-000000");
    assert!(show_at(&r.root, Some(&r.host), Some("../x")).is_err());
}

// ---- apply (§7) and the record (§9) ----

#[test]
fn apply_pauses_the_jobs_as_the_owner_once_and_records_it() {
    let r = rig(&[job("backup", "备份"), job("report", "日报"), job("other", "别的")]);
    cron::change(&r.host, None, |f| f.edit("report", Patch { enabled: Some(false), ..Patch::default() }, Who::Host, T - 500)).unwrap();
    r.plans(RUN, json!({"plans": [{"title": "清缓存", "kind": "advice", "steps": "s"}, pause_plan("停备份和日报", json!(["backup", "report"]))]}));
    let sig = r.sig(2);
    let out = r.apply(2, &sig);
    assert_eq!(out["ok"], true, "{out}");
    let rec = &out["record"];
    assert_eq!(
        (rec["paused"].clone(), rec["skipped"].clone(), rec["kind"].as_str(), rec["title"].as_str(), rec["by"].clone()),
        (json!(["backup"]), json!(["report"]), Some("pause_host_cron"), Some("停备份和日报"), json!({"via": "cli"}))
    );
    let f = r.file();
    let backup = f.find("backup").unwrap();
    assert!(!backup.enabled && backup.owner_stopped() && backup.updated_at_ms == T, "stopped as the owner's");
    let report = f.find("report").unwrap();
    assert_eq!((report.enabled, report.updated_by), (false, Who::Host), "one off already is left as it is");
    assert!(f.find("other").unwrap().enabled);
    // The Host may not switch it on again.
    let mut again = f.clone();
    assert_eq!(again.edit("backup", Patch { enabled: Some(true), ..Patch::default() }, Who::Host, T + 1), Err(cron::OWNER_STOPPED.into()));
    let edits = r.edits();
    let last = edits.last().unwrap();
    assert_eq!((last["by"].as_str(), last["act"].as_str(), last["jobId"].as_str()), (Some("owner"), Some("disable"), Some("backup")));
    assert_eq!(edits.iter().filter(|e| e["act"] == "disable").count(), 1);
    // Once only.
    let second = r.apply(2, &sig);
    assert_eq!((second["ok"].clone(), second["error"].as_str()), (json!(false), Some(plans::DONE)));
    assert_eq!(r.show(Some(RUN))["plans"][1]["done"], T);
    assert!(r.show(Some(RUN))["plans"][0].get("done").is_none());
    // Advice is never carried out.
    assert_eq!(r.apply(1, "")["error"], plans::ADVICE_ONLY);
    // Every try is recorded, newest first.
    let log = log_at(&r.root);
    assert_eq!(log.iter().map(|l| l["ok"] == true).collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(log[1]["error"], plans::DONE);
    assert_eq!(log[2]["run"], RUN);
    assert_eq!(log[2]["plan"], 2);
}

#[test]
fn a_sig_that_does_not_match_changes_nothing() {
    let r = rig(&[job("backup", "备份")]);
    r.plans(RUN, json!({"plans": [pause_plan("停备份", json!(["backup"]))]}));
    let before = std::fs::read(r.host.join(cron::FILE)).unwrap();
    let out = r.apply(1, "0000000000000000");
    assert_eq!((out["ok"].clone(), out["error"].as_str()), (json!(false), Some(plans::CHANGED)));
    // The file changed after the person saw it: plan 1 is another one now.
    let seen = r.sig(1);
    r.plans(RUN, json!({"plans": [pause_plan("别的", json!(["backup"])), pause_plan("停备份", json!(["backup"]))]}));
    assert_eq!(r.apply(2, &seen)["error"], plans::CHANGED);
    assert_eq!(std::fs::read(r.host.join(cron::FILE)).unwrap(), before);
    assert!(r.edits().is_empty());
    let log = log_at(&r.root);
    assert_eq!(log.len(), 2);
    assert!(log.iter().all(|l| l["ok"] == false && l["error"] == plans::CHANGED));
}

#[test]
fn a_missing_job_changes_nothing() {
    let r = rig(&[job("backup", "备份"), job("report", "日报")]);
    r.plans(RUN, json!({"plans": [pause_plan("停三条", json!(["backup", "report", "gone"]))]}));
    let before = std::fs::read(r.host.join(cron::FILE)).unwrap();
    let out = r.apply(1, "");
    assert_eq!(out["error"], "Host 没有这条定时任务：gone");
    // Gone between `show` and `apply`: all are checked before any is touched.
    let ids = ["backup".to_string(), "gone".to_string()];
    assert_eq!(pause(&r.host, Some(&r.ap), &ids, T), Err("Host 没有这条定时任务：gone".into()));
    assert_eq!(std::fs::read(r.host.join(cron::FILE)).unwrap(), before);
    assert!(r.edits().is_empty());
    assert_eq!(log_at(&r.root)[0]["ok"], false);
}

#[test]
fn without_a_host_there_is_nothing_to_pause() {
    let r = rig(&[]);
    r.plans(RUN, json!({"plans": [pause_plan("停备份", json!(["backup"]))]}));
    let ask = Ask { run: RUN.into(), plan: 1, sig: "x".into() };
    let out = apply_at(&r.root, None, None, &ask, json!({"via": "app"}), T);
    assert_eq!(out["error"], plans::NO_HOST);
    assert_eq!(out["record"]["by"], json!({"via": "app"}));
    for (run, plan, want) in [("../x", 1, "没有这次诊断：../x"), ("20261213-000000", 1, "没有这次诊断：20261213-000000"), (RUN, 9, "没有第 9 个方案")] {
        let ask = Ask { run: run.into(), plan, sig: String::new() };
        assert_eq!(apply_at(&r.root, Some(&r.host), None, &ask, json!({"via": "cli"}), T)["error"], want);
    }
    assert_eq!(log_at(&r.root).len(), 4, "failures are recorded too");
}

#[test]
fn an_approved_command_loses_its_approval_when_paused() {
    let mut c = job("build", "编译");
    c.payload = Payload::Command { command: Some("make".into()), argv: None, cwd: None, env: None };
    let r = rig(&[c]);
    cron::change(&r.host, None, |f| {
        Approved::add(&r.ap, f.find("build").unwrap())?;
        f.approve("build").map(|_| ())
    })
    .unwrap();
    assert!(Approved::load(Some(&r.ap)).0.contains_key("build"));
    r.plans(RUN, json!({"plans": [pause_plan("停编译", json!(["build"]))]}));
    let out = r.apply(1, &r.sig(1));
    assert_eq!(out["ok"], true, "{out}");
    assert!(!Approved::load(Some(&r.ap)).0.contains_key("build"), "as the owner's stop on the settings page");
}

#[test]
fn the_log_keeps_the_newest_hundred() {
    let r = rig(&[]);
    for i in 0..105 {
        let ask = Ask { run: RUN.into(), plan: i + 1, sig: String::new() };
        apply_at(&r.root, None, None, &ask, json!({"via": "cli"}), T + i as i64);
    }
    let log = log_at(&r.root);
    assert_eq!(log.len(), 100);
    assert_eq!((log[0]["plan"].as_u64(), log[99]["plan"].as_u64()), (Some(105), Some(6)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(plans::log_path(&r.root)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

// ---- the prompt (§4) and TASK.md (§5) ----

#[test]
fn the_prompt_is_the_users_and_empty_is_the_default() {
    let t = tempfile::tempdir().unwrap();
    let v = prompt_get(t.path());
    assert_eq!((v["text"].as_str(), v["default"].as_bool()), (Some(DEFAULT_PROMPT), Some(true)));
    assert_eq!(v["path"], json!(t.path().join(DIR).join(PROMPT_FILE)));
    assert!(!t.path().join(DIR).join(PROMPT_FILE).exists(), "reading writes nothing");
    let v = prompt_set(t.path(), "只看磁盘");
    assert_eq!((v["text"].as_str(), v["default"].as_bool()), (Some("只看磁盘"), Some(false)));
    assert_eq!(prompt_get(t.path())["text"], "只看磁盘");
    assert_eq!(std::fs::read_to_string(t.path().join(DIR).join(PROMPT_FILE)).unwrap(), "只看磁盘");
    let v = prompt_set(t.path(), "  \n");
    assert_eq!((v["text"].as_str(), v["default"].as_bool()), (Some(DEFAULT_PROMPT), Some(true)));
    assert_eq!(std::fs::read_to_string(t.path().join(DIR).join(PROMPT_FILE)).unwrap(), DEFAULT_PROMPT);
    assert_eq!(prompt_set(t.path(), &"x".repeat(PROMPT_MAX + 1))["ok"], false);
    // An empty file is the default too.
    std::fs::write(t.path().join(DIR).join(PROMPT_FILE), "").unwrap();
    assert_eq!(prompt_get(t.path())["default"], true);
}

#[test]
fn task_has_the_prompt_and_raps_part() {
    let t = tempfile::tempdir().unwrap();
    let now = chrono::Local::now();
    let jobs = ok_jobs(&[job("backup", "每小时备份")]);
    let load = json!({"ok": true, "cpu": 97});
    let (run, dir) = prepare(t.path(), now, "claude", |d| section(d, &load, &jobs)).unwrap();
    assert_eq!(run, now.format("%Y%m%d-%H%M%S").to_string());
    assert_eq!(std::fs::read_to_string(t.path().join(DIR).join(PROMPT_FILE)).unwrap(), DEFAULT_PROMPT, "the default, written once");
    let task = std::fs::read_to_string(dir.join(TASK_FILE)).unwrap();
    assert!(task.starts_with("# 找出这台电脑为什么忙"));
    assert!(task.contains(&dir.join(PLANS_FILE).display().to_string()), "{task}");
    assert!(task.contains("\"cpu\": 97") && !task.contains("\"ok\""));
    assert!(task.contains("- `backup`「每小时备份」：每 1 小时，送话：看看，开着"));
    assert!(task.contains("pause_host_cron") && task.contains("不要运行 `rapp host cron`"));
    let meta: Value = serde_json::from_slice(&std::fs::read(dir.join(RUN_FILE)).unwrap()).unwrap();
    assert_eq!(meta, json!({"at": now.timestamp_millis(), "tool": "claude", "term": null}));
    // The user's prompt is kept, and a second run the same second has a name of its own.
    prompt_set(t.path(), "我的提示词");
    let (again, dir2) = prepare(t.path(), now, "codex", |d| section(d, &json!({"ok": false, "error": "no data"}), &None)).unwrap();
    assert_eq!(again, format!("{run}-2"));
    let task = std::fs::read_to_string(dir2.join(TASK_FILE)).unwrap();
    assert!(task.starts_with("我的提示词\n\n---"));
    assert!(task.contains("没读到余力（no data）") && task.contains("没有（这台电脑上没有 Host）"));
    assert_eq!(std::fs::read_to_string(t.path().join(DIR).join(PROMPT_FILE)).unwrap(), "我的提示词");
}

// ---- the AI tool (§3) ----

#[test]
fn the_tool_asked_then_the_hosts_then_the_first_found() {
    let found = |p: &str| p == "opencode" || p == "agy";
    let start = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(choose_tool(Some("codex"), &start(&["claude"]), found).unwrap(), "codex");
    assert!(choose_tool(Some("rm -rf"), &[], found).is_err());
    assert_eq!(choose_tool(Some(" "), &start(&["/opt/homebrew/bin/claude", "--dangerously-skip-permissions"]), found).unwrap(), "claude");
    assert_eq!(choose_tool(None, &start(&["agy", "--settings", "{}"]), |_| false).unwrap(), "agy");
    assert_eq!(choose_tool(None, &start(&[""]), found).unwrap(), "opencode", "the table's order");
    assert_eq!(choose_tool(None, &[], found).unwrap(), "opencode");
    assert_eq!(choose_tool(None, &[], |_| false).unwrap_err(), NO_TOOL);
}

#[test]
fn each_tool_takes_its_first_line_its_own_way() {
    let line = "读 /d/TASK.md，照它做";
    assert_eq!(argv_for("claude", line), ["claude", line]);
    assert_eq!(argv_for("codex", line), ["codex", line]);
    assert_eq!(argv_for("gemini", line), ["gemini", line]);
    assert_eq!(argv_for("opencode", line), ["opencode", "--prompt", line]);
    assert_eq!(argv_for("agy", line), ["agy", "--prompt-interactive", line]);
    assert_eq!(first_line(Path::new("/d/TASK.md")), line);
}

// ---- start, through the service ----

#[tokio::test]
async fn start_opens_the_terminal_as_a_person_would() {
    let mut d = dev(|_| Some(json!({"ok": true, "term": CHILD, "name": TERM_NAME}))).await;
    let out = start(&d.svc.state, Some("claude"), true).await;
    assert_eq!(out["ok"], true, "{out}");
    let dir = PathBuf::from(out["dir"].as_str().unwrap());
    let run = out["run"].as_str().unwrap();
    assert!(valid_run(run));
    assert_eq!(dir, d.dir.path().join(DIR).join(run));
    assert_eq!((out["term"].as_str(), out["tool"].as_str()), (Some(CHILD), Some("claude")));
    let task = dir.join(TASK_FILE);
    let asked = d.next().await;
    assert_eq!(
        asked,
        json!({"op": "open_cmd", "here": ID, "caller": null, "name": "资源诊断", "cwd": dir, "argv": ["claude", format!("读 {}，照它做", task.display())]})
    );
    let text = std::fs::read_to_string(&task).unwrap();
    assert!(text.contains(DEFAULT_PROMPT.trim_end()) && text.contains(&dir.join(PLANS_FILE).display().to_string()));
    let meta: Value = serde_json::from_slice(&std::fs::read(dir.join(RUN_FILE)).unwrap()).unwrap();
    assert_eq!((meta["tool"].as_str(), meta["term"].as_str()), (Some("claude"), Some(CHILD)));
    let shown = show_at(d.dir.path(), None, None).unwrap();
    assert_eq!((shown["state"].as_str(), shown["run"].as_str()), (Some("waiting"), Some(run)));
}

#[tokio::test]
async fn a_terminal_not_opened_leaves_no_run() {
    let d = dev(|_| Some(json!({"error": "no shell"}))).await;
    let out = start(&d.svc.state, Some("codex"), true).await;
    assert_eq!((out["ok"].as_bool(), out["error"].as_str(), out["tool"].as_str()), (Some(false), Some("no shell"), Some("codex")));
    assert!(plans::runs(&d.dir.path().join(DIR)).is_empty());
}

#[tokio::test]
async fn start_is_for_macs_only() {
    let mut d = dev(|_| Some(json!({"ok": true, "term": CHILD}))).await;
    assert_eq!(start(&d.svc.state, Some("claude"), false).await, err(NOT_SUPPORTED));
    assert!(d.asked.try_recv().is_err(), "nothing was opened");
    assert!(!d.dir.path().join(DIR).exists());
}

/// Through the local IPC: every answer names its `act`; `via` is the app's or the command line's.
#[tokio::test]
async fn the_ipc_answers_with_the_act() {
    let d = dev(|_| Some(json!({"ok": true, "term": CHILD}))).await;
    let mut c = d.client(&[json!({"cmd": "diag", "act": "prompt_get"})]).await;
    let v = crate::term_cmd::tests::reply(&mut c).await;
    assert_eq!((v["ok"].as_bool(), v["act"].as_str(), v["default"].as_bool()), (Some(true), Some("prompt_get"), Some(true)));
    let mut c = d.client(&[json!({"cmd": "diag", "act": "show"})]).await;
    assert_eq!(crate::term_cmd::tests::reply(&mut c).await, json!({"ok": true, "act": "show", "state": "none", "plans": []}));
    let mut c = d.client(&[json!({"cmd": "diag", "act": "nope"})]).await;
    let v = crate::term_cmd::tests::reply(&mut c).await;
    assert_eq!((v["ok"].as_bool(), v["act"].as_str()), (Some(false), Some("nope")));
    let mut c = d.client(&[json!({"cmd": "diag", "act": "apply", "run": RUN, "plan": 1, "sig": "x", "via": "app"})]).await;
    let v = crate::term_cmd::tests::reply(&mut c).await;
    assert_eq!((v["act"].as_str(), v["record"]["by"].clone()), (Some("apply"), json!({"via": "app"})));
}

#[test]
fn via_is_the_apps_or_the_command_lines() {
    for (given, want) in [(json!("app"), "app"), (json!("cli"), "cli"), (json!("remote"), "cli"), (Value::Null, "cli")] {
        let cmd = json!({"cmd": "diag", "act": "apply", "via": given, "device": "mini"});
        assert_eq!(via_of(&cmd), want);
        assert!(matches!(op_of(&cmd).unwrap(), Op::Diag { via: Some(v), .. } if v == want));
    }
    assert!(op_of(&json!({"cmd": "diag"})).is_err());
    assert!(op_of(&json!({"cmd": "diag", "act": "apply", "plan": "one"})).is_err());
}

/// The IPC gives the other device longer than the request itself waits for its reply.
#[test]
fn another_device_is_given_long_enough() {
    let op = |act: &str| Op::Diag { act: act.into(), run: None, plan: None, sig: None, tool: None, text: None, via: None };
    assert!(wait_for(&op("start")) >= rapp_conn::dial::reply_wait(&op("start")) + Duration::from_secs(10));
    assert!(wait_for(&op("apply")) >= rapp_conn::dial::reply_wait(&op("apply")) + Duration::from_secs(10));
}

#[test]
fn only_a_key_trusted_device_may_ask() {
    let peer = Peer { addr: "10.0.0.2:1".into(), name: Some("iPad".into()), id: Some("111222333".into()), path: "lan", fp: None, guest: false };
    assert_eq!(admitted(&peer), Err("not supported"));
    assert_eq!(by_remote(&peer), json!({"via": "remote", "device": "111222333", "name": "iPad"}));
}
