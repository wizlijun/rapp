//! `rapp metric put|ls|rm|pick` (roundtable spec §10, §11): the two bars over each avatar, through the local service's
//! IPC (`metric_put`, `metric_ls`, `metric_rm`, `metric_pick`). The owner's two are pushed from outside; a Host's
//! `LD` and `TK` are rApp's own, read from the same load and quota `rapp load` and `rapp tokens` show.

use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::say::{columns, plain};
use serde_json::{json, Value};
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
/// Longer than the service's own wait for the other devices and the center service.
const CALL: Duration = Duration::from_secs(40);

#[derive(Debug, PartialEq)]
pub enum What {
    Put { who: String, name: String, abbr: String, value: f64, level: Option<String>, note: Option<String>, ttl: Option<u64> },
    Ls { who: Option<String> },
    Rm { who: String, name: String },
    Pick { who: String, names: Vec<String> },
}

pub const VERBS: [&str; 4] = ["put", "ls", "rm", "pick"];

/// `--abbr`: exactly two characters.
fn abbr_ok(a: &str) -> bool {
    a.chars().count() == 2 && !a.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// `metric <verb> …`; `--json` anywhere.
pub fn parse(verb: &str, args: &[String]) -> Result<(What, bool), String> {
    let mut json = false;
    let (mut who, mut name, mut abbr, mut value, mut level, mut note, mut ttl) = (None, None, None, None, None, None, None);
    let mut words = Vec::new();
    let mut it = args.iter();
    let take = |it: &mut std::slice::Iter<String>, flag: &str, what: &str| -> Result<String, String> {
        it.next().cloned().ok_or_else(|| format!("{flag} 后面要写{what}"))
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--who" => who = Some(take(&mut it, "--who", "me 或设备")?),
            "--name" if matches!(verb, "put" | "rm") => name = Some(take(&mut it, "--name", "名字")?),
            "--abbr" if verb == "put" => abbr = Some(take(&mut it, "--abbr", "两个字符的缩写")?),
            "--value" if verb == "put" => {
                let v = take(&mut it, "--value", "0 到 100 的数")?;
                value = Some(v.parse::<f64>().ok().filter(|v| (0.0..=100.0).contains(v)).ok_or("--value 要写 0 到 100 的数")?);
            }
            "--level" if verb == "put" => {
                let l = take(&mut it, "--level", "ok、warn 或 danger")?;
                if !matches!(l.as_str(), "ok" | "warn" | "danger") {
                    return Err("--level 只认 ok、warn、danger".into());
                }
                level = Some(l);
            }
            "--note" if verb == "put" => note = Some(take(&mut it, "--note", "一句话")?),
            "--ttl" if verb == "put" => {
                let t = take(&mut it, "--ttl", "秒数")?;
                ttl = Some(t.parse::<u64>().ok().filter(|t| *t > 0).ok_or("--ttl 要写大于 0 的秒数")?);
            }
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            w => words.push(w.to_string()),
        }
    }
    let who_or_me = |who: Option<String>| who.unwrap_or_else(|| "me".into());
    let what = match verb {
        "put" => {
            if let Some(w) = words.first() {
                return Err(format!("多写了：{w}"));
            }
            let abbr = abbr.ok_or("要写 --abbr")?;
            if !abbr_ok(&abbr) {
                return Err("--abbr 要正好 2 个字符".into());
            }
            What::Put {
                who: who_or_me(who),
                name: name.ok_or("要写 --name")?,
                abbr,
                value: value.ok_or("要写 --value")?,
                level,
                note,
                ttl,
            }
        }
        "ls" => {
            if let Some(w) = words.first() {
                return Err(format!("多写了：{w}"));
            }
            What::Ls { who }
        }
        "rm" => {
            let name = match (name, words.as_slice()) {
                (Some(n), []) => n,
                (None, [n]) => n.clone(),
                (None, []) => return Err("要写删哪一条的名字".into()),
                (_, [.., extra]) => return Err(format!("多写了：{extra}")),
            };
            What::Rm { who: who_or_me(who), name }
        }
        "pick" => {
            if words.is_empty() {
                return Err("要写一两个名字".into());
            }
            if words.len() > 2 {
                return Err(format!("多写了：{}", words[2]));
            }
            if words.len() == 2 && words[0] == words[1] {
                return Err("两个名字不能一样".into());
            }
            What::Pick { who: who_or_me(who), names: words }
        }
        v => return Err(format!("不认识的命令：metric {v}")),
    };
    Ok((what, json))
}

fn text(v: &Value) -> String {
    plain(v.as_str().unwrap_or(""))
}

/// 「东家」 for `me`, else the device's name (its id when the reply has no name for it).
fn who_name(who: &str, names: &Value) -> String {
    if who == "me" {
        return "东家".into();
    }
    match names[who].as_str().filter(|n| !n.is_empty()) {
        Some(n) => plain(n),
        None => plain(who),
    }
}

fn level_word(l: &str) -> &'static str {
    match l {
        "warn" => "注意",
        "danger" => "危险",
        _ => "正常",
    }
}

/// 「刚才」, 「12 分钟前」, 「3 小时前」, 「2 天前」.
pub fn ago(at: u64, now: u64) -> String {
    let s = now.saturating_sub(at);
    if s < 60 {
        "刚才".into()
    } else if s < 3600 {
        format!("{} 分钟前", s / 60)
    } else if s < 86400 {
        format!("{} 小时前", s / 3600)
    } else {
        format!("{} 天前", s / 86400)
    }
}

fn num(v: &Value) -> String {
    v.as_f64().map_or("—".into(), |x| format!("{:.0}", x))
}

/// What `rapp metric ls` prints: a row per metric, then what each avatar shows.
pub fn table(r: &Value, now: u64) -> String {
    let names = &r["names"];
    let mut rows = vec![["谁", "名字", "缩写", "还剩", "级别", "量的时间", "一句话"].map(String::from).to_vec()];
    for m in r["metrics"].as_array().into_iter().flatten() {
        let mut when = ago(m["at"].as_u64().unwrap_or(0), now);
        if m["stale"] == true {
            when.push_str("（旧了）");
        }
        let note = text(&m["note"]);
        rows.push(vec![
            who_name(m["who"].as_str().unwrap_or(""), names),
            text(&m["name"]),
            text(&m["abbr"]),
            num(&m["value"]),
            level_word(m["level"].as_str().unwrap_or("")).into(),
            when,
            if note.is_empty() { "—".into() } else { note },
        ]);
    }
    let mut out = if rows.len() > 1 { columns(&rows) } else { "还没有指标\n".into() };
    let shown: Vec<String> = r["pick"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(who, p)| {
            let ps: Vec<String> = p.as_array().into_iter().flatten().map(text).collect();
            let has = |n: &str| r["metrics"].as_array().into_iter().flatten().any(|m| m["who"] == who.as_str() && m["name"] == n);
            let ps: Vec<String> = ps.into_iter().map(|n| if has(&n) { n } else { format!("{n}（还没接入）") }).collect();
            format!("{} {}", who_name(who, names), if ps.is_empty() { "还没接入".into() } else { ps.join("、") })
        })
        .collect();
    if !shown.is_empty() {
        out.push_str(&format!("头上显示：{}\n", shown.join("；")));
    }
    out
}

/// The line after a change: what the center service did with it.
fn center_note(r: &Value) -> String {
    match r["center"].as_str().unwrap_or("") {
        "ok" => String::new(),
        "no_center" => "（没有中心服务，只存在本机）".into(),
        "too_old" => "（中心服务版本太旧，只存在本机）".into(),
        e => format!("（中心服务没写上：{}，只存在本机）", plain(e)),
    }
}

/// The words and the exit code for an error the service sent.
pub fn fail_of(e: &str) -> (&'static str, String) {
    match e {
        "unknown name" => ("no_device", "没有这样的设备".into()),
        "builtin" => ("usage", "load、quota 是 rApp 自己算的，不能推，也不能删".into()),
        "bad abbr" => ("usage", "--abbr 要正好 2 个字符".into()),
        "bad value" => ("usage", "--value 要写 0 到 100 的数".into()),
        "bad level" => ("usage", "--level 只认 ok、warn、danger".into()),
        "bad ttl" => ("usage", "--ttl 要写大于 0、不超过 30 天的秒数".into()),
        "bad name" => ("usage", "名字只能用字母、数字和 - _ .，最多 32 个字符".into()),
        "bad names" => ("usage", "要写一两个不一样的名字".into()),
        "too many" => ("failed", "一个人最多 20 条，先删掉几条".into()),
        "not found" => ("failed", "没有这一条".into()),
        "unknown cmd" => ("unsupported", "本机的 rApp 服务版本太旧，不支持".into()),
        e => ("failed", format!("没有成功：{}", plain(e))),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    let ask = match &what {
        What::Put { who, name, abbr, value, level, note, ttl } => {
            let mut c = json!({"cmd": "metric_put", "who": who, "name": name, "abbr": abbr, "value": value});
            if let Some(l) = level {
                c["level"] = json!(l);
            }
            if let Some(n) = note {
                c["note"] = json!(n);
            }
            if let Some(t) = ttl {
                c["ttl"] = json!(t);
            }
            c
        }
        What::Ls { who } => {
            let mut c = json!({"cmd": "metric_ls"});
            if let Some(w) = who {
                c["who"] = json!(w);
            }
            c
        }
        What::Rm { who, name } => json!({"cmd": "metric_rm", "who": who, "name": name}),
        What::Pick { who, names } => json!({"cmd": "metric_pick", "who": who, "names": names}),
    };
    let r = match ipc::call(ask, CALL).await {
        Ok(r) => r,
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    };
    if r["ok"] != true {
        let (code, line) = fail_of(r["error"].as_str().unwrap_or(""));
        out.fail(code, &line, None);
    }
    let mut body = r.clone();
    body.as_object_mut().map(|o| o.remove("ok"));
    match what {
        What::Ls { .. } => out.ok(body, table(&r, now()).trim_end()),
        What::Put { who, abbr, value, ttl, .. } => {
            let who = if who == "me" { "东家".to_string() } else { plain(&who) };
            let hours = ttl.unwrap_or(6 * 3600) as f64 / 3600.0;
            let line = format!("推好了：{who} {} {value:.0}，{hours:.1} 小时后算旧了{}", plain(&abbr), center_note(&r));
            out.ok(body, &line)
        }
        What::Rm { name, .. } => out.ok(body, &format!("删掉了 {}{}", plain(&name), center_note(&r))),
        What::Pick { who, names } => {
            let who = if who == "me" { "东家".to_string() } else { plain(&who) };
            out.ok(body, &format!("{who}头上显示 {}{}", names.iter().map(|n| plain(n)).collect::<Vec<_>>().join("、"), center_note(&r)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, bool), String> {
        let words: Vec<String> = s.split_whitespace().map(String::from).collect();
        parse(&words[0], &words[1..])
    }

    #[test]
    fn put_parses_and_checks_the_numbers() {
        assert_eq!(
            p("put --name sleep --abbr SL --value 62 --json"),
            Ok((What::Put { who: "me".into(), name: "sleep".into(), abbr: "SL".into(), value: 62.0, level: None, note: None, ttl: None }, true))
        );
        assert_eq!(
            p("put --who mini --name x --abbr 睡眠 --value 0 --level danger --note 少 --ttl 60"),
            Ok((
                What::Put { who: "mini".into(), name: "x".into(), abbr: "睡眠".into(), value: 0.0, level: Some("danger".into()), note: Some("少".into()), ttl: Some(60) },
                false
            ))
        );
        assert_eq!(p("put --name x --abbr S --value 1"), Err("--abbr 要正好 2 个字符".into()));
        assert_eq!(p("put --name x --abbr SLP --value 1"), Err("--abbr 要正好 2 个字符".into()));
        assert_eq!(p("put --name x --abbr SL --value 101"), Err("--value 要写 0 到 100 的数".into()));
        assert_eq!(p("put --name x --abbr SL --value x"), Err("--value 要写 0 到 100 的数".into()));
        assert_eq!(p("put --name x --abbr SL --value 1 --level hot"), Err("--level 只认 ok、warn、danger".into()));
        assert_eq!(p("put --name x --abbr SL --value 1 --ttl 0"), Err("--ttl 要写大于 0 的秒数".into()));
        assert_eq!(p("put --abbr SL --value 1"), Err("要写 --name".into()));
        assert_eq!(p("put --name x --value 1"), Err("要写 --abbr".into()));
        assert_eq!(p("put --name x --abbr SL"), Err("要写 --value".into()));
        assert_eq!(p("put --name x --abbr SL --value 1 extra"), Err("多写了：extra".into()));
    }

    #[test]
    fn ls_rm_pick_parse() {
        assert_eq!(p("ls"), Ok((What::Ls { who: None }, false)));
        assert_eq!(p("ls --who me --json"), Ok((What::Ls { who: Some("me".into()) }, true)));
        assert_eq!(p("ls x"), Err("多写了：x".into()));
        assert_eq!(p("ls --abbr SL"), Err("不认识的选项：--abbr".into()));
        assert_eq!(p("rm sleep"), Ok((What::Rm { who: "me".into(), name: "sleep".into() }, false)));
        assert_eq!(p("rm --who mini --name x"), Ok((What::Rm { who: "mini".into(), name: "x".into() }, false)));
        assert_eq!(p("rm"), Err("要写删哪一条的名字".into()));
        assert_eq!(p("rm a b"), Err("多写了：b".into()));
        assert_eq!(p("pick --who me sleep mood"), Ok((What::Pick { who: "me".into(), names: vec!["sleep".into(), "mood".into()] }, false)));
        assert_eq!(p("pick --who mini quota"), Ok((What::Pick { who: "mini".into(), names: vec!["quota".into()] }, false)));
        assert_eq!(p("pick a b c"), Err("多写了：c".into()));
        assert_eq!(p("pick a a"), Err("两个名字不能一样".into()));
        assert_eq!(p("pick"), Err("要写一两个名字".into()));
    }

    #[test]
    fn the_table_tells_stale_and_missing() {
        let r = json!({
            "metrics": [
                {"who":"me","name":"sleep","abbr":"SL","value":62.0,"level":"ok","at":1000,"ttl":21600,"from":"put"},
                {"who":"d1","name":"load","abbr":"LD","value":72,"level":"danger","note":"磁盘快满了","at":400,"ttl":300,"from":"builtin","stale":true},
            ],
            "pick": {"me": ["sleep", "mood"], "d1": ["load", "quota"]},
            "names": {"d1": "mini\u{1b}[31m"},
        });
        let t = table(&r, 1060);
        let cells: Vec<Vec<&str>> = t.lines().map(|l| l.split_whitespace().collect()).collect();
        assert_eq!(cells[1], ["东家", "sleep", "SL", "62", "正常", "1", "分钟前", "—"]);
        assert_eq!(cells[2], ["mini[31m", "load", "LD", "72", "危险", "11", "分钟前（旧了）", "磁盘快满了"]);
        assert_eq!(t.lines().last().unwrap(), "头上显示：mini[31m load、quota（还没接入）；东家 sleep、mood（还没接入）");
        assert!(!t.contains('\u{1b}'));
        assert_eq!(table(&json!({"metrics": [], "pick": {}}), 0), "还没有指标\n");
    }

    #[test]
    fn ages_read_like_words() {
        assert_eq!(ago(100, 130), "刚才");
        assert_eq!(ago(100, 100 + 12 * 60), "12 分钟前");
        assert_eq!(ago(0, 3 * 3600 + 5), "3 小时前");
        assert_eq!(ago(0, 2 * 86400), "2 天前");
        assert_eq!(ago(500, 100), "刚才");
    }

    #[test]
    fn service_errors_read_as_words() {
        assert_eq!(fail_of("bad abbr").0, "usage");
        assert_eq!(fail_of("unknown name"), ("no_device", "没有这样的设备".to_string()));
        assert_eq!(fail_of("x\ny").1, "没有成功：xy");
    }
}
