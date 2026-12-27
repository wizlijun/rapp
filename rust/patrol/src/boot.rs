//! 开机接回 (boot-resume spec §7): what the Host is woken with once the terminals the machine took away came back, out of
//! rapp-term's `boot` answer. The whole list goes into `.rapp-host/boot-resume.md`; the reason in the wake has it too when it
//! is short, else only where the file is.

use serde_json::Value;
use std::path::Path;

/// The list, in the Host's directory: rApp's, the Host only reads it.
pub const LIST: &str = "boot-resume.md";
/// A reason longer than this, in bytes, says where the list is instead.
pub const INLINE_MAX: usize = 1500;

/// The programs whose conversations are taken up.
const AGENTS: [&str; 6] = ["claude", "codex", "opencode", "agy", "dsh-tui", "gemini"];

fn kind_word(k: &str) -> &'static str {
    match k {
        "kept" => "常驻的",
        "adopted" => "东家交给你的",
        "crew" => "你派的小弟",
        _ => "东家开的",
    }
}

/// Why only the shell was opened; `prog`: the program the terminal ran (`many`: two of it in one directory).
fn why_word(w: Option<&str>, prog: Option<&str>) -> String {
    match w {
        Some("many") => {
            let p = prog.map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p)).unwrap_or("这个程序");
            format!("同目录有两个 {p}，拿不准哪个是哪次对话")
        }
        Some("nocmd") => "没记下命令".into(),
        Some("untyped") => "命令没敲进去".into(),
        Some("ungated") => "门禁出了错".into(),
        _ => "拿不准是哪次对话".into(),
    }
}

/// What came of one row: the conversation, for a program that has one, and the command.
fn outcome(r: &Value) -> String {
    let s = |k: &str| r[k].as_str();
    let agent = s("prog").is_some_and(|p| AGENTS.contains(&p.rsplit(['/', '\\']).next().unwrap_or(p)));
    let both = |convo: &str, cmd: &str| if agent { format!("对话{convo}；命令{cmd}") } else { format!("命令{cmd}") };
    match (s("state"), s("ran")) {
        (Some("open"), Some("convo")) if s("how") == Some("latest") => both("接上了（这个目录最近一次）", "跑起来了"),
        (Some("open"), Some("convo")) => both("接上了", "跑起来了"),
        (Some("open"), Some("waiting")) => both("还没接（等东家点头）", "在等东家点头"),
        (Some("open"), Some("host")) => both("还没接（在等你上岗）", "在等你上岗"),
        (Some("open"), Some("shell")) => format!("只开了 shell（{}）；命令没跑", why_word(s("why"), s("prog"))),
        (Some("open"), Some(_)) => "开出来了，命令还没敲".into(),
        (Some("open"), None) => "东家自己打开了".into(),
        (Some("retry"), _) => "没接上（窗口没开出来，会再试）".into(),
        (Some("stopped"), _) => "没接上（10 分钟里断了 4 次，停了）".into(),
        (Some("gone"), _) => "开出来以后又关了".into(),
        _ => "还没开出来（会再试）".into(),
    }
}

/// The reason to wake the Host with, and the whole list, out of a `boot` answer `v`; none when there is nothing to say: nobody
/// came back, the Host's number did not change, and none was left over.
pub fn text(v: &Value) -> Option<(String, String)> {
    let rows = v["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
    let (old, new) = (v["host"]["old"].as_str(), v["host"]["new"].as_str());
    let over = v["over"].as_u64().unwrap_or(0);
    let moved = matches!((old, new), (Some(o), Some(n)) if o != n);
    if rows.is_empty() && !moved && over == 0 {
        return None;
    }
    let n = rows.iter().filter(|r| r["state"] == "open").count();
    let mut lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let (name, id) = (r["name"].as_str().unwrap_or("-"), r["id"].as_str().unwrap_or("-"));
            format!("{} {name}：{id} 没变；{}", kind_word(r["kind"].as_str().unwrap_or("")), outcome(r))
        })
        .collect();
    match (old, new) {
        (Some(o), Some(n)) if o != n => lines.push(format!("你自己的终端：{o} → {n}")),
        (Some(_), Some(_)) => lines.push("你自己的终端：编号没变".into()),
        _ => {}
    }
    if over > 0 {
        lines.push(format!("还有 {over} 个没接回，在恢复框里"));
    }
    let head = format!("开机接回了 {n} 个终端");
    let path = format!("{}/{LIST}", crate::store::STATE);
    let reason = format!("{head}：{}（单子也在 {path}）", lines.join("；"));
    let reason = if reason.len() > INLINE_MAX { format!("{head}，单子在 {path}，共 {} 行", lines.len()) } else { reason };
    let list = format!("# 开机接回\n\n{head}。\n\n{}\n", lines.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n"));
    Some((reason, list))
}

/// Writes the list of `v` into the Host's directory `dir` and queues its reason to wake the Host; whether there was one.
pub fn queue(dir: &Path, v: &Value) -> Result<bool, String> {
    let Some((reason, list)) = text(v) else { return Ok(false) };
    let state = dir.join(crate::store::STATE);
    std::fs::create_dir_all(&state).map_err(|e| e.to_string())?;
    let tmp = state.join(format!("{LIST}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, list).and_then(|()| std::fs::rename(&tmp, state.join(LIST))).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    crate::round::queue_wake(dir, &reason)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[allow(clippy::too_many_arguments)]
    fn row(id: &str, name: &str, kind: &str, prog: Option<&str>, state: &str, ran: Option<&str>, how: Option<&str>, why: Option<&str>) -> Value {
        json!({"id": id, "name": name, "kind": kind, "prog": prog, "state": state, "ran": ran, "how": how, "why": why})
    }

    #[test]
    fn one_line_each_with_old_and_new_numbers() {
        let v = json!({"rows": [
            row("term:pty:k1", "kid", "crew", Some("claude"), "open", Some("convo"), Some("id"), None),
            row("term:pty:k2", "tail", "owner", Some("tail"), "open", Some("waiting"), Some("none"), None),
        ], "host": {"old": "term:pty:a", "new": "term:pty:b"}, "over": 0});
        let (reason, list) = text(&v).unwrap();
        assert!(reason.starts_with("开机接回了 2 个终端："), "{reason}");
        assert!(reason.contains("你派的小弟 kid：term:pty:k1 没变；对话接上了；命令跑起来了"), "{reason}");
        assert!(reason.contains("东家开的 tail：term:pty:k2 没变；命令在等东家点头"), "{reason}");
        assert!(reason.contains("你自己的终端：term:pty:a → term:pty:b"), "{reason}");
        assert!(reason.ends_with("（单子也在 .rapp-host/boot-resume.md）"), "{reason}");
        assert_eq!(list.lines().filter(|l| l.starts_with("- ")).count(), 3, "{list}");
    }

    #[test]
    fn only_the_shell_says_why() {
        let say = |why: Option<&str>| {
            let v = json!({"rows": [row("term:pty:k", "a", "owner", Some("agy"), "open", Some("shell"), Some("latest"), why)], "host": {}});
            text(&v).unwrap().0
        };
        assert!(say(Some("many")).contains("只开了 shell（同目录有两个 agy，"));
        let v = json!({"rows": [row("term:pty:k", "a", "owner", Some("/opt/bin/gemini"), "open", Some("shell"), Some("latest"), Some("many"))], "host": {}});
        assert!(text(&v).unwrap().0.contains("只开了 shell（同目录有两个 gemini，"));
        assert!(say(Some("latest")).contains("只开了 shell（拿不准是哪次对话）"));
        assert!(say(Some("nocmd")).contains("只开了 shell（没记下命令）"));
        let v = json!({"rows": [row("term:pty:k", "a", "kept", Some("agy"), "open", Some("convo"), Some("latest"), None)], "host": {}});
        assert!(text(&v).unwrap().0.contains("常驻的 a：term:pty:k 没变；对话接上了（这个目录最近一次）"));
        let v = json!({"rows": [row("term:pty:k", "a", "adopted", None, "retry", None, None, None)], "host": {}});
        let r = text(&v).unwrap().0;
        assert!(r.starts_with("开机接回了 0 个终端") && r.contains("东家交给你的 a") && r.contains("窗口没开出来，会再试"), "{r}");
    }

    #[test]
    fn a_long_list_goes_to_the_file() {
        let rows: Vec<Value> =
            (0..30).map(|i| row(&format!("term:pty:{i:016x}"), &format!("终端{i}"), "owner", Some("npm"), "open", Some("convo"), Some("none"), None)).collect();
        let v = json!({"rows": rows, "host": {"old": "term:pty:a", "new": "term:pty:a"}});
        let (reason, list) = text(&v).unwrap();
        assert!(reason.len() <= 200, "{reason}");
        assert_eq!(reason, "开机接回了 30 个终端，单子在 .rapp-host/boot-resume.md，共 31 行");
        assert_eq!(list.lines().filter(|l| l.starts_with("- ")).count(), 31);
        assert!(list.contains("你自己的终端：编号没变"));
    }

    #[test]
    fn nothing_to_say() {
        assert_eq!(text(&json!({"rows": [], "host": {"old": "term:pty:a", "new": "term:pty:a"}, "over": 0})), None);
        assert_eq!(text(&json!({"rows": [], "host": {"old": null, "new": "term:pty:a"}})), None);
        let d = tempfile::tempdir().unwrap();
        assert_eq!(queue(d.path(), &json!({"rows": []})), Ok(false));
        assert!(crate::round::wakes(d.path()).is_empty());
    }

    #[test]
    fn the_rest_is_in_the_restore_box_and_it_is_queued() {
        let v = json!({"rows": [], "host": {}, "over": 3});
        assert!(text(&v).unwrap().0.contains("还有 3 个没接回，在恢复框里"));
        let d = tempfile::tempdir().unwrap();
        assert_eq!(queue(d.path(), &v), Ok(true));
        let q = crate::round::wakes(d.path());
        assert_eq!(q.len(), 1);
        assert!(q[0].starts_with("开机接回了 0 个终端"), "{q:?}");
        let list = std::fs::read_to_string(d.path().join(".rapp-host").join(LIST)).unwrap();
        assert!(list.contains("- 还有 3 个没接回，在恢复框里"), "{list}");
    }
}
