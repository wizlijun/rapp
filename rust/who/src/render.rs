//! The text of `rapp who ls` (spec §7.1): for the Hosts that read it as much as for people.

use std::collections::BTreeMap;

use chrono::TimeZone;
use serde_json::{Map, Value};

use crate::{parse_id, Id, STALE_MS};

const HOUR_MS: u64 = 3600 * 1000;

fn local(ms: u64) -> String {
    chrono::Local
        .timestamp_millis_opt(ms as i64)
        .single()
        .map_or_else(|| ms.to_string(), |t| t.format("%m-%d %H:%M").to_string())
}

/// One line of plain text: a line break inside a field would split the entry or fake a line of its
/// own, and an escape (ESC and the other control characters) could move the terminal's cursor or
/// colour what follows. Each of them, and the Unicode line and paragraph separators, becomes a space.
fn one(t: &str) -> String {
    t.chars().map(|c| if c.is_control() || c == '\u{2028}' || c == '\u{2029}' { ' ' } else { c }).collect()
}

fn s(rec: &Map<String, Value>, f: &str) -> String {
    one(rec.get(f).and_then(Value::as_str).unwrap_or(""))
}

#[derive(Default)]
struct Group<'a> {
    host: Option<&'a Map<String, Value>>,
    svcs: BTreeMap<&'a str, &'a Map<String, Value>>,
}

/// `all` is `GET /who/v1/all` as is. `copy_of` is when the cached copy was taken, when the center service could not
/// be reached; the copy's age is then said first, and the last line dates the directory to it.
pub fn render_ls(all: &Value, now_ms: u64, copy_of: Option<u64>) -> String {
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for (id, e) in all["entries"].as_object().into_iter().flatten() {
        let (Some(pid), Some(rec)) = (parse_id(id), e["rec"].as_object()) else { continue };
        let g = groups.entry(pid.device().to_string()).or_default();
        match pid {
            Id::Host { .. } => g.host = Some(rec),
            Id::Svc { .. } => {
                g.svcs.insert(id, rec);
            }
        }
    }

    let mut out = Vec::new();
    if let Some(t) = copy_of {
        out.push(format!("中心服务连不上，这是 {} 的副本", local(t)));
    }
    if groups.is_empty() {
        out.push("目录是空的，还没有 Host 写过".into());
    }
    for (device, g) in &groups {
        if !out.is_empty() {
            out.push(String::new());
        }
        match g.host {
            Some(h) => {
                let names: Vec<String> = [s(h, "name"), s(h, "device_name")].into_iter().filter(|n| !n.trim().is_empty()).collect();
                if names.is_empty() {
                    out.push(format!("设备 {device}"));
                } else {
                    out.push(format!("{} ({device})", names.join(" · ")));
                }
            }
            None => out.push(format!("设备 {device}（没有 Host 条目）")),
        }
        if let Some(h) = g.host {
            for (f, label) in [("scope", "范围"), ("note", "备注")] {
                let t = s(h, f);
                if !t.trim().is_empty() {
                    out.push(format!("  {label}：{t}"));
                }
            }
            let duties = h.get("duties").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            if duties.is_empty() {
                out.push("  职责：还没有".into());
            } else {
                out.push("  职责：".into());
                for d in duties {
                    out.push(format!("    {}  {}", one(d["id"].as_str().unwrap_or("")), one(d["text"].as_str().unwrap_or(""))));
                }
            }
        }
        if g.svcs.is_empty() {
            out.push("  服务：还没有".into());
            continue;
        }
        out.push("  服务：".into());
        for (id, rec) in &g.svcs {
            out.push(format!("    {}", svc_line(rec, &all["seen"][*id], now_ms)));
        }
    }
    out.push(String::new());
    out.push(format!("目录 {} 的样子", local(copy_of.unwrap_or(now_ms))));
    out.join("\n") + "\n"
}

/// `<name>  <title>  <does>  <state>  <where>  <ports>`.
fn svc_line(rec: &Map<String, Value>, seen: &Value, now_ms: u64) -> String {
    let mut parts = vec![s(rec, "name"), s(rec, "title"), s(rec, "does")];
    parts.push(state(seen, now_ms));
    if let Some((k, v)) = rec.get("runs_in").and_then(Value::as_object).and_then(|o| o.iter().next()) {
        let v = one(v.as_str().unwrap_or(""));
        parts.push(match k.as_str() {
            "term" => format!("终端「{v}」"),
            "app" => format!("app「{v}」"),
            _ => v,
        });
    }
    let ports: Vec<String> =
        rec.get("ports").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(|p| format!(":{p}")).collect();
    if !ports.is_empty() {
        parts.push(ports.join(" "));
    }
    parts.retain(|p| !p.is_empty());
    parts.join("  ")
}

fn state(seen: &Value, now_ms: u64) -> String {
    let word = match seen["state"].as_str() {
        Some("up") => "在跑",
        Some("down") => "停了",
        _ => return "没核对过".into(),
    };
    let at = seen["at"].as_u64().unwrap_or(0);
    let age = now_ms.saturating_sub(at);
    if age <= STALE_MS {
        return word.into();
    }
    let hours = age / HOUR_MS;
    let ago = if hours < 48 { format!("{hours} 小时") } else { format!("{} 天", hours / 24) };
    format!("{word}（{ago}没核对了）")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const H: u64 = 3600 * 1000;
    const NOW: u64 = 1_800_000_000_000;

    fn all() -> serde_json::Value {
        let e = |rec: serde_json::Value| json!({"v":1,"at":NOW - H,"rec":rec});
        json!({
            "store":"s1","seq":9,
            "entries":{
                "host:250068177": e(json!({"device":"250068177","device_name":"MacBook","name":"森·太一",
                    "scope":"个人电脑：写作、记账","duties":[{"id":"terms","text":"这台 Mac 上的终端归我管","approved":"2026-12-10"}]})),
                "svc:250068177:asr": e(json!({"device":"250068177","name":"asr","title":"语音转文字","does":"把录音转成文字",
                    "runs_in":{"term":"asr"},"check":{"port":8790},"ports":[8790]})),
                "svc:250068177:mail": e(json!({"device":"250068177","name":"mail","title":"发票收件","does":"收发票邮件",
                    "runs_in":{"app":"Mail"},"check":{"app":"Mail"}})),
                "host:111111111": e(json!({"device":"111111111","device_name":"Studio","name":"阿明","duties":[]})),
                "svc:111111111:ocr": e(json!({"device":"111111111","name":"ocr","title":"认字","does":"把图片里的字认出来",
                    "runs_in":{"other":"launchd 的 com.x.ocr"},"check":{"process":"ocr"}})),
                "svc:111111111:sum": e(json!({"device":"111111111","name":"sum","title":"摘要","does":"把长文写成摘要",
                    "runs_in":{"term":"sum"},"check":{"term":"sum"},"ports":[9000,9001]})),
            },
            "seen":{
                "svc:250068177:asr":{"state":"up","at":NOW - 60_000},
                "svc:250068177:mail":{"state":"down","at":NOW - 60_000},
                "svc:111111111:sum":{"state":"up","at":NOW - 3 * H},
            }
        })
    }

    fn line_of<'a>(out: &'a str, needle: &str) -> &'a str {
        out.lines().find(|l| l.contains(needle)).unwrap_or_else(|| panic!("no line with {needle}:\n{out}"))
    }

    #[test]
    fn render_groups_by_device() {
        let out = render_ls(&all(), NOW, None);
        let pos = |s: &str| out.find(s).unwrap_or_else(|| panic!("no {s}:\n{out}"));
        assert!(pos("森·太一") < pos("语音转文字"));
        assert!(pos("森·太一") < pos("发票收件"));
        assert!(pos("阿明") < pos("认字"));
        assert!(pos("阿明") < pos("摘要"));
        // One device's group is not split by the other's.
        assert!((pos("森·太一") < pos("阿明")) == (pos("发票收件") < pos("阿明")));
        assert!(line_of(&out, "语音转文字").contains("在跑"));
        assert!(line_of(&out, "语音转文字").contains("8790"));
        assert!(line_of(&out, "语音转文字").contains("终端「asr」"));
        assert!(line_of(&out, "发票收件").contains("停了"));
        assert!(line_of(&out, "认字").contains("没核对过"));
        assert!(line_of(&out, "摘要").contains("3 小时没核对了"));
        assert!(!line_of(&out, "语音转文字").contains("没核对"));
        assert!(out.contains("范围：个人电脑：写作、记账"));
        assert!(out.contains("这台 Mac 上的终端归我管"));
        assert!(out.lines().last().unwrap().starts_with("目录 "));
        assert!(out.lines().last().unwrap().ends_with(" 的样子"));
        assert!(!out.starts_with("中心服务连不上"));
    }

    #[test]
    fn render_copy_line() {
        let out = render_ls(&all(), NOW, Some(NOW - 5 * H));
        assert!(out.lines().next().unwrap().starts_with("中心服务连不上，这是"), "{out}");
        assert!(out.lines().next().unwrap().ends_with("的副本"), "{out}");
    }

    #[test]
    fn render_keeps_each_field_on_its_line() {
        let mut a = all();
        let h = &mut a["entries"]["host:250068177"]["rec"];
        h["name"] = json!("森·\n太一");
        h["device_name"] = json!("Mac\r\nBook");
        h["scope"] = json!("个人电脑\n  服务：");
        h["note"] = json!("白天常开\r夜里睡眠");
        h["duties"][0]["text"] = json!("终端\n    fake  伪造的职责");
        let s = &mut a["entries"]["svc:250068177:asr"]["rec"];
        s["title"] = json!("语音\n转文字");
        s["does"] = json!("把录音转成文字\n    fake  伪造的服务  在跑");
        let out = render_ls(&a, NOW, None);
        let mut plain = all();
        plain["entries"]["host:250068177"]["rec"]["note"] = json!("白天常开");
        assert_eq!(out.lines().count(), render_ls(&plain, NOW, None).lines().count(), "{out}");
        assert!(!out.contains('\r'), "{out}");
        assert!(!out.lines().any(|l| l.trim_start().starts_with("fake")), "{out}");
        assert!(line_of(&out, "森·").contains("太一"));
        assert!(line_of(&out, "森·").contains("Mac  Book"));
        assert!(line_of(&out, "范围：").contains("个人电脑"));
        assert!(line_of(&out, "备注：").contains("夜里睡眠"));
        assert!(line_of(&out, "伪造的职责").contains("terms"));
        assert!(line_of(&out, "伪造的服务").contains("asr"));
        assert!(line_of(&out, "语音").contains("转文字"));
    }

    #[test]
    fn render_drops_escapes_and_separators() {
        assert_eq!(one("a\u{1b}[31mb\tc\u{7f}d\u{85}e\u{2028}f\u{2029}g"), "a [31mb c d e f g");
        assert_eq!(one("森·太一 ok"), "森·太一 ok");
        let mut a = all();
        a["entries"]["svc:250068177:asr"]["rec"]["does"] = json!("把录音\u{1b}[2J转成\u{2028}文字");
        let out = render_ls(&a, NOW, None);
        assert!(!out.contains('\u{1b}') && !out.contains('\u{2028}'), "{out}");
        assert!(line_of(&out, "把录音").contains("[2J转成 文字"), "{out}");
    }

    #[test]
    fn render_host_without_name() {
        let mut a = all();
        a["entries"]["host:111111111"]["rec"]["name"] = json!("");
        let out = render_ls(&a, NOW, None);
        assert!(out.lines().any(|l| l == "Studio (111111111)"), "{out}");
        assert!(!out.lines().any(|l| l.starts_with(" · ")), "{out}");
        a["entries"]["host:111111111"]["rec"]["device_name"] = json!("");
        let out = render_ls(&a, NOW, None);
        assert!(out.lines().any(|l| l == "设备 111111111"), "{out}");
    }

    #[test]
    fn render_note_days_and_lone_services() {
        let mut a = all();
        a["entries"]["host:111111111"]["rec"]["note"] = json!("白天常开，夜里睡眠");
        a["seen"]["svc:111111111:sum"] = json!({"state":"down","at":NOW - 3 * 24 * H - H});
        a["entries"]["svc:222222222:tts"] = json!({"v":1,"at":NOW,"rec":{"device":"222222222","name":"tts","title":"念字",
            "does":"把字念出来","runs_in":{"term":"tts"},"check":{"term":"tts"}}});
        let out = render_ls(&a, NOW, None);
        assert!(out.contains("  备注：白天常开，夜里睡眠"), "{out}");
        assert!(line_of(&out, "摘要").contains("停了（3 天没核对了）"), "{out}");
        assert!(line_of(&out, "222222222").contains("没有 Host 条目"), "{out}");
        assert!(out.find("222222222").unwrap() < out.find("念字").unwrap(), "{out}");
    }

    #[test]
    fn render_copy_dates_the_last_line() {
        let t = NOW - 5 * H;
        let out = render_ls(&all(), NOW, Some(t));
        assert_eq!(out.lines().last().unwrap(), format!("目录 {} 的样子", local(t)));
        assert_ne!(local(t), local(NOW));
    }

    #[test]
    fn render_empty() {
        let out = render_ls(&json!({"store":"s","seq":0,"entries":{},"seen":{}}), NOW, None);
        assert!(out.contains("目录是空的"), "{out}");
    }
}
