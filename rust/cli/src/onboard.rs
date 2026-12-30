//! `rapp host onboard` (host-onboard spec 2026-12-31 §4): the owner starts a Host's onboarding from the round table. The task
//! sheet goes to that Host, who reads it with `task`; `again` asks it for three more faces or voices; `show` is what the
//! round table shows. Starting and asking again are the owner's (the owner's token: in a Host's terminal there is none, and
//! it ends with 5, as `rapp host face pick`).

use crate::face::{put, refused};
use crate::ipc::{self, Gone};
use rapp_patrol::onboard::NOTE_MAX;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `start` and `again` say it to the Host there and then, on another device too; `show` asks its device for a while.
const CALL: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Show { on: String },
    /// `note`: the owner's words for the sheet, at most [`NOTE_MAX`] characters; `only`: `face` or `voice`.
    Start { on: String, note: Option<String>, only: Option<String> },
    /// Three more of `which` (`face` or `voice`), with the owner's `words`.
    Again { on: String, which: String, words: Option<String> },
    Task,
}

pub const USAGE: &str = "要写 show、start、again 或 task";

/// Only the owner starts an onboarding: here there is no owner's token to be had.
pub const OWNER_LINE: &str = "没做 · 只有东家能发起入职：这里拿不到 rApp 的东家凭据（Host、小弟和它们开的程序都拿不到）。在圆桌或你自己的终端里做";
const OLD_SERVICE: &str = "没做 · 本机的 rApp 服务太旧，不认 host onboard；先升级";

/// `args`: what follows `rapp host onboard`. Gives the command and `--json`.
pub fn parse(args: &[String]) -> Result<(Cmd, bool), String> {
    let (mut json, mut words, mut note, mut note_file, mut only, mut said) = (false, Vec::new(), None, None, None, None);
    let mut it = args.iter();
    let value = |it: &mut std::slice::Iter<String>, flag: &str| it.next().filter(|v| !v.is_empty()).cloned().ok_or_else(|| format!("{flag} 后面要写东西"));
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--note" => note = Some(value(&mut it, "--note")?),
            "--note-file" => note_file = Some(PathBuf::from(value(&mut it, "--note-file")?)),
            "--only" => only = Some(value(&mut it, "--only")?),
            "--words" => said = Some(value(&mut it, "--words")?),
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            w => words.push(w.to_string()),
        }
    }
    let Some((verb, rest)) = words.split_first() else { return Err(USAGE.into()) };
    for (flag, given, wants) in [("--note", note.is_some() || note_file.is_some(), "start"), ("--only", only.is_some(), "start"), ("--words", said.is_some(), "again")] {
        if given && verb != wants {
            return Err(format!("{flag} 只用在 {wants}"));
        }
    }
    let dev = |rest: &[String]| rest.first().cloned().ok_or_else(|| "要写设备（名字或编号，rapp hosts 看）".to_string());
    let at_most = |rest: &[String], n: usize| match rest.get(n) {
        Some(w) => Err(format!("多写了：{w}")),
        None => Ok(()),
    };
    let short = |s: &Option<String>| match s {
        Some(s) if s.chars().count() > NOTE_MAX => Err(format!("补充最多 {NOTE_MAX} 字")),
        _ => Ok(()),
    };
    let cmd = match verb.as_str() {
        "show" => {
            at_most(rest, 1)?;
            Cmd::Show { on: dev(rest)? }
        }
        "task" => {
            at_most(rest, 0)?;
            Cmd::Task
        }
        "start" => {
            at_most(rest, 1)?;
            let on = dev(rest)?;
            if let Some(f) = note_file {
                if note.is_some() {
                    return Err("--note 和 --note-file 只写一个".into());
                }
                let t = std::fs::read_to_string(&f).map_err(|e| format!("读不了 {}：{e}", f.display()))?;
                let t = t.trim();
                if t.is_empty() {
                    return Err(format!("{} 是空的", f.display()));
                }
                note = Some(t.to_string());
            }
            if let Some(o) = only.as_deref().filter(|o| !["face", "voice"].contains(o)) {
                return Err(format!("--only 后面写 face 或 voice：{o}"));
            }
            short(&note)?;
            Cmd::Start { on, note, only }
        }
        "again" => {
            at_most(rest, 2)?;
            let which = rest.get(1).filter(|w| ["face", "voice"].contains(&w.as_str())).cloned().ok_or("again 后面写设备和 face 或 voice")?;
            short(&said)?;
            Cmd::Again { on: dev(rest)?, which, words: said }
        }
        v => return Err(format!("不认识的命令：host onboard {v}")),
    };
    Ok((cmd, json))
}

/// The request for `cmd`; `local`: the service's `local/`, where the owner's token is. `Err((code, line))` when it is not
/// sent.
pub fn request(cmd: &Cmd, local: &Path) -> Result<Value, (String, String)> {
    let owner = |c: Value| ipc::with_owner_in(c, local).map_err(|e| if e == ipc::OWNER_ONLY_LINE { ("owner only".to_string(), OWNER_LINE.to_string()) } else { ("unsupported".to_string(), OLD_SERVICE.to_string()) });
    let with = |mut c: Value, key: &str, v: &Option<String>| {
        if let Some(v) = v {
            c[key] = json!(v);
        }
        c
    };
    Ok(match cmd {
        Cmd::Show { on } => json!({"cmd": "host_onboard", "op": "show", "device": on}),
        Cmd::Task => json!({"cmd": "host_onboard", "op": "task"}),
        Cmd::Start { on, note, only } => owner(with(with(json!({"cmd": "host_onboard_start", "device": on}), "note", note), "only", only))?,
        Cmd::Again { on, which, words } => owner(with(json!({"cmd": "host_onboard_again", "device": on, "which": which}), "words", words))?,
    })
}

fn half_word(which: &str) -> &'static str {
    if which == "voice" {
        "声音"
    } else {
        "长相"
    }
}

/// What a refusal of `cmd` says.
pub fn line_of(cmd: &Cmd, r: &Value) -> String {
    match r["error"].as_str().unwrap_or("") {
        "no_center" => "没做 · 这台没有接中心服务：入职记录放在中心服务里".into(),
        "center_down" => "中心服务连不上，什么也没写、什么也没送；过一会再来".into(),
        "usage" => format!("没做 · {}", r["message"].as_str().unwrap_or("写法不对")),
        "no_task" if *cmd == Cmd::Task => "东家还没有给你发入职任务单".into(),
        "no_task" => "还没有给这位发过入职任务单：先 rapp host onboard start".into(),
        "not_wanted" => format!("没做 · 这次入职没要{}", half_word(match cmd {
            Cmd::Again { which, .. } => which,
            _ => "",
        })),
        "face_picked" => "长相已经挑定了，不能再来三个（要改定了的脸，不走入职）".into(),
        "owner only" => OWNER_LINE.into(),
        "unknown cmd" => OLD_SERVICE.into(),
        "not_running" => "rApp 服务没在运行".into(),
        e => format!("没做成：{e}"),
    }
}

/// The one line `start` and `again` say when they are done.
pub fn head(cmd: &Cmd, r: &Value) -> String {
    let (Cmd::Start { on, .. } | Cmd::Again { on, .. }) = cmd else { return String::new() };
    let name = r["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(on);
    let queued = r["task"]["state"] == "queued";
    match (cmd, queued) {
        (Cmd::Start { .. }, false) => format!("任务单发给{name}了"),
        (Cmd::Start { .. }, true) => format!("{name}不在线，任务单排着，等上线了自己开始"),
        (_, false) => format!("已经告诉{name}再来三个"),
        (_, true) => format!("{name}不在线，「再来三个」排着，等上线了送到"),
    }
}

/// Items of a list: strings as they are, entries by their title or name.
fn items(v: &Value) -> String {
    let a: Vec<String> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().or_else(|| x["title"].as_str()).or_else(|| x["name"].as_str()).map(String::from))
        .collect();
    a.join("、")
}

/// What `show` says: the Host, how far its face, its voice and its sheet are, then what rApp has of it (nothing made up).
pub fn show_lines(r: &Value) -> Vec<String> {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let face = match r["face"]["status"].as_str().unwrap_or("none") {
        "none" => "还没开始".to_string(),
        "candidates" => match r["face"]["candidates"].as_array().map_or(0, Vec::len) {
            0 => "等东家挑".into(),
            n => format!("等东家挑（{n} 个候选）"),
        },
        st => crate::face::status_word(st).to_string(),
    };
    let voice = match r["voice"]["status"].as_str().unwrap_or("none") {
        "candidates" => format!("等东家挑（{} 段）", r["voice"]["candidates"].as_array().map_or(0, Vec::len)),
        "picked" => "挑定了".into(),
        _ => "还没开始".into(),
    };
    let mut task = match r["task"]["state"].as_str().unwrap_or("none") {
        "queued" => "排着：还不在线，上线后送到",
        "sent" => "发出去了，在做",
        "waiting_owner" => "等东家挑",
        "done" => "都定了",
        _ => "还没发",
    }
    .to_string();
    if let Some(w) = r["task"]["last_word"].as_str().filter(|w| !w.is_empty()) {
        task = format!("{task} · {w}");
    }
    let mut out = vec![format!("{} · {}", s(&r["name"]), s(&r["device"])), format!("长相：{face}"), format!("声音：{voice}"), format!("任务单：{task}")];
    let p = &r["params"];
    let has = |k: &str| p.get(k).is_some_and(|v| !v.is_null());
    if has("since") {
        out.push(format!("入职 {}", s(&p["since"])));
    }
    if has("call") {
        out.push(format!("叫东家「{}」", s(&p["call"])));
    }
    if has("harness") {
        let model = p["model"].as_str().map(|m| format!("（{m}）")).unwrap_or_default();
        out.push(format!("用 {}{model}", s(&p["harness"])));
    }
    if has("duties") {
        out.push(format!("职责：{}", items(&p["duties"])));
    }
    if has("services") {
        out.push(format!("服务：{}", items(&p["services"])));
    }
    if let Some(soul) = p["soul"].as_object() {
        let mut each: Vec<String> = soul.iter().map(|(k, v)| format!("{k} {}", v.as_str().map_or_else(|| v.to_string(), String::from))).collect();
        each.sort();
        out.push(format!("性格：{}", each.join("、")));
    }
    if has("bearing") {
        out.push(format!("气质：{}", s(&p["bearing"])));
    }
    if has("intro") {
        out.push(format!("介绍：{}", s(&p["intro"])));
    }
    if has("mcp") {
        out.push(format!("MCP：{}", items(&p["mcp"])));
    }
    out
}

pub async fn run(cmd: Cmd, json_out: bool) -> ! {
    let ask = match request(&cmd, &ipc::local_dir()) {
        Ok(a) => a,
        Err((code, line)) => refused(json_out, &code, &line, &json!({})),
    };
    // The exit codes are `rapp host face`'s (`face::exit_of`), via `refused`.
    let r = match ipc::call(ask, CALL).await {
        Ok(r) => r,
        Err(Gone) => json!({"ok": false, "error": "not_running"}),
    };
    if r["ok"] != true {
        let code = r["error"].as_str().unwrap_or("").to_string();
        refused(json_out, &code, &line_of(&cmd, &r), &r)
    }
    let lines = match &cmd {
        Cmd::Show { .. } => show_lines(&r),
        Cmd::Task => vec![r["task"].as_str().unwrap_or("").trim_end().to_string()],
        _ => vec![head(&cmd, &r)],
    };
    put(json_out, &r, &lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::exit_of;

    fn p(s: &str) -> Result<(Cmd, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn onboard_parse() {
        assert_eq!(p("show 278612169 --json").unwrap(), (Cmd::Show { on: "278612169".into() }, true));
        assert_eq!(p("task").unwrap(), (Cmd::Task, false));
        assert_eq!(p("start 小静").unwrap().0, Cmd::Start { on: "小静".into(), note: None, only: None });
        assert_eq!(p("start 小静 --note 先画脸 --only face").unwrap().0, Cmd::Start { on: "小静".into(), note: Some("先画脸".into()), only: Some("face".into()) });
        assert_eq!(p("start 小静 --only voice --json").unwrap(), (Cmd::Start { on: "小静".into(), note: None, only: Some("voice".into()) }, true));
        assert_eq!(p("again 小静 face").unwrap().0, Cmd::Again { on: "小静".into(), which: "face".into(), words: None });
        assert_eq!(p("again 小静 voice --words 再沉一点").unwrap().0, Cmd::Again { on: "小静".into(), which: "voice".into(), words: Some("再沉一点".into()) });

        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("note.md");
        std::fs::write(&f, "头发短一点\n声音别太甜\n").unwrap();
        let file = f.display().to_string();
        assert_eq!(p(&format!("start 小静 --note-file {file}")).unwrap().0, Cmd::Start { on: "小静".into(), note: Some("头发短一点\n声音别太甜".into()), only: None });
        let long = "字".repeat(NOTE_MAX + 1);
        std::fs::write(&f, &long).unwrap();
        assert_eq!(p(&format!("start 小静 --note-file {file}")).unwrap_err(), "补充最多 500 字");
        assert_eq!(p(&format!("start 小静 --note {}", "字".repeat(NOTE_MAX))).unwrap().0, Cmd::Start { on: "小静".into(), note: Some("字".repeat(NOTE_MAX)), only: None });
        std::fs::write(&f, " \n").unwrap();
        assert_eq!(p(&format!("start 小静 --note-file {file}")).unwrap_err(), format!("{file} 是空的"));
        for (bad, why) in [
            ("", USAGE.to_string()),
            ("x", "不认识的命令：host onboard x".into()),
            ("show", "要写设备（名字或编号，rapp hosts 看）".into()),
            ("show a b", "多写了：b".into()),
            ("task a", "多写了：a".into()),
            ("start", "要写设备（名字或编号，rapp hosts 看）".into()),
            (&*format!("start a --note x --note-file {file}"), "--note 和 --note-file 只写一个".into()),
            (&*format!("start a --note {long}"), "补充最多 500 字".into()),
            ("start a --note-file /nope/note.md", "读不了 /nope/note.md".into()),
            ("start a --only both", "--only 后面写 face 或 voice：both".into()),
            ("start a --only", "--only 后面要写东西".into()),
            ("again a", "again 后面写设备和 face 或 voice".into()),
            ("again a hair", "again 后面写设备和 face 或 voice".into()),
            ("again a face b", "多写了：b".into()),
            (&*format!("again a voice --words {long}"), "补充最多 500 字".into()),
            ("again a face --note x", "--note 只用在 start".into()),
            ("start a --words x", "--words 只用在 again".into()),
            ("show a --only face", "--only 只用在 start".into()),
            ("task --x", "不认识的选项：--x".into()),
        ] {
            let got = p(bad).unwrap_err();
            assert!(got.starts_with(&why), "{bad}: {got}");
        }
    }

    /// Spec §4 R4.2: starting, asking again and picking a voice are the owner's. A Host's sandbox has no owner's token:
    /// refused before anything is sent, with 5.
    #[test]
    fn onboard_and_voice_pick_take_the_owners_token() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        let start = Cmd::Start { on: "278612169".into(), note: Some("先画脸".into()), only: Some("face".into()) };
        let again = Cmd::Again { on: "278612169".into(), which: "voice".into(), words: Some("再沉一点".into()) };
        let pick = crate::face::Cmd::Pick { on: "278612169".into(), n: 4, words: None, voice: true };
        let (code, line) = request(&start, t.path()).unwrap_err();
        assert_eq!((code.as_str(), line.as_str(), exit_of(&code)), ("owner only", OWNER_LINE, 5));
        assert_eq!(exit_of(&request(&again, t.path()).unwrap_err().0), 5);
        let (code, line) = crate::face::request(&pick, t.path()).unwrap_err();
        assert_eq!((exit_of(&code), line.as_str()), (5, crate::face::OWNER_LINE));
        assert_eq!(exit_of(&request(&start, &t.path().join("none")).unwrap_err().0), 5, "a service from before: still nothing done");

        std::fs::write(t.path().join("owner.token"), "fake-owner\n").unwrap();
        assert_eq!(request(&start, t.path()).unwrap(), json!({"cmd": "host_onboard_start", "device": "278612169", "note": "先画脸", "only": "face", "owner": "fake-owner"}));
        assert_eq!(request(&Cmd::Start { on: "1".into(), note: None, only: None }, t.path()).unwrap(), json!({"cmd": "host_onboard_start", "device": "1", "owner": "fake-owner"}));
        assert_eq!(request(&again, t.path()).unwrap(), json!({"cmd": "host_onboard_again", "device": "278612169", "which": "voice", "words": "再沉一点", "owner": "fake-owner"}));
        assert_eq!(request(&Cmd::Again { on: "1".into(), which: "face".into(), words: None }, t.path()).unwrap(), json!({"cmd": "host_onboard_again", "device": "1", "which": "face", "owner": "fake-owner"}));
        assert_eq!(crate::face::request(&pick, t.path()).unwrap(), json!({"cmd": "host_face_pick", "device": "278612169", "n": 4, "voice": true, "owner": "fake-owner"}));
        // Reading is anybody's.
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        assert_eq!(request(&Cmd::Show { on: "1".into() }, t.path()).unwrap(), json!({"cmd": "host_onboard", "op": "show", "device": "1"}));
        assert_eq!(request(&Cmd::Task, t.path()).unwrap(), json!({"cmd": "host_onboard", "op": "task"}));
        assert_eq!(line_of(&start, &json!({"error": "owner only"})), OWNER_LINE);
        assert_eq!((exit_of("center_down"), exit_of("no_center"), exit_of("no_task"), exit_of("not_wanted")), (4, 4, 1, 1));
    }

    #[test]
    fn what_it_says() {
        let start = Cmd::Start { on: "278612169".into(), note: None, only: None };
        let again = Cmd::Again { on: "278612169".into(), which: "voice".into(), words: None };
        assert_eq!(line_of(&start, &json!({"error": "center_down"})), "中心服务连不上，什么也没写、什么也没送；过一会再来");
        assert_eq!(line_of(&start, &json!({"error": "no_center"})), "没做 · 这台没有接中心服务：入职记录放在中心服务里");
        assert_eq!(line_of(&start, &json!({"error": "usage", "message": "这位没有 Host"})), "没做 · 这位没有 Host");
        assert_eq!(line_of(&again, &json!({"error": "not_wanted"})), "没做 · 这次入职没要声音");
        assert_eq!(line_of(&again, &json!({"error": "face_picked"})), "长相已经挑定了，不能再来三个（要改定了的脸，不走入职）");
        assert_eq!(line_of(&again, &json!({"error": "no_task"})), "还没有给这位发过入职任务单：先 rapp host onboard start");
        assert_eq!(line_of(&Cmd::Task, &json!({"error": "no_task"})), "东家还没有给你发入职任务单");
        assert_eq!(line_of(&Cmd::Task, &json!({"error": "unknown cmd"})), "没做 · 本机的 rApp 服务太旧，不认 host onboard；先升级");

        let sent = json!({"ok": true, "name": "小静", "task": {"state": "sent"}});
        assert_eq!(head(&start, &sent), "任务单发给小静了");
        assert_eq!(head(&start, &json!({"ok": true, "task": {"state": "queued"}})), "278612169不在线，任务单排着，等上线了自己开始");
        assert_eq!(head(&again, &sent), "已经告诉小静再来三个");
        assert_eq!(head(&again, &json!({"ok": true, "name": "小静", "task": {"state": "queued"}})), "小静不在线，「再来三个」排着，等上线了送到");

        let shown = json!({"ok": true, "device": "278612169", "name": "小静",
            "params": {"since": "2026-12-30", "call": "东家", "harness": "claude", "model": "claude-opus-5-6",
                "duties": [{"id": "draw", "title": "画一身", "does": "…"}], "services": [{"name": "rapp-draw", "title": "画图"}],
                "soul": {"humor": 4, "candor": 5}, "bearing": "安静", "intro": "画画的", "mcp": ["figma"]},
            "face": {"status": "candidates", "candidates": [1, 2, 3], "picked": null},
            "voice": {"status": "none", "candidates": [], "picked": null},
            "task": {"state": "waiting_owner", "last_word": "在等画师（小三不在线）"}});
        assert_eq!(
            show_lines(&shown),
            [
                "小静 · 278612169",
                "长相：等东家挑（3 个候选）",
                "声音：还没开始",
                "任务单：等东家挑 · 在等画师（小三不在线）",
                "入职 2026-12-30",
                "叫东家「东家」",
                "用 claude（claude-opus-5-6）",
                "职责：画一身",
                "服务：画图",
                "性格：candor 5、humor 4",
                "气质：安静",
                "介绍：画画的",
                "MCP：figma",
            ]
        );
        let bare = json!({"ok": true, "device": "1", "name": "阿一", "params": {}, "face": {"status": "none"}, "voice": {"status": "candidates", "candidates": [{"n": 1}, {"n": 2}]}, "task": {"state": "none"}});
        assert_eq!(show_lines(&bare), ["阿一 · 1", "长相：还没开始", "声音：等东家挑（2 段）", "任务单：还没发"], "what rApp has not got is not shown");
    }
}
