//! A Host's onboarding (onboard spec 2026-12-31 §5): the owner starts it in the round table, rApp writes a task sheet and
//! sends it to that Host, who finds the painter and the voice service itself; the owner picks a face and a voice. Pure:
//! what is wanted, the sheet, the lines sent, the state read from the record, the card and the voice, and when to nudge.
//! The service keeps the records in the center service (`host-onboard`) and does the sending.

use chrono::DateTime;
use serde_json::Value;

/// The owner's words added in the onboarding page, in characters at most (spec §12.1 U5).
pub const NOTE_MAX: usize = 500;
/// What the Host is sent when its task sheet is written (spec R5.1).
pub const START_LINE: &str = "入职：东家给你发了入职任务单。运行 rapp host onboard task 读它，照 rapp-host-face 技能做。";
/// How long after the sheet is sent, with nothing come and no word from the Host, rApp says so itself (spec R5.6).
pub const NUDGE_AFTER_MS: u64 = 60 * 60 * 1000;

/// The key of the asks about the onboarding of the Host on `device` (spec §5): the Host's, rApp's nudge, the one marked
/// handled after the picks.
pub fn key(device: &str) -> String {
    format!("onboard:{device}")
}

/// The sentence the voice candidates read (spec R5.3).
pub fn ref_text(name: &str) -> String {
    format!("你好，我是{name}。今天的活我接了，做完第一时间告诉你。有拿不准的地方，我会先来问。")
}

/// What the Host is sent when the owner wants three more of `which` (`face` or `voice`), with their words (spec R5.4).
pub fn again_line(which: &str, words: &str) -> String {
    let what = if which == "face" { "长相" } else { "声音" };
    match words.trim() {
        "" => format!("入职：东家要{what}再来三个"),
        w => format!("入职：东家要{what}再来三个：{w}"),
    }
}

/// What rApp says itself an hour after the sheet went out with no word back (spec R5.6).
pub fn nudge_line(name: &str) -> String {
    format!("入职任务单发出去 60 分钟了，{name}还没有回话。")
}

/// The halves wanted (`face`, `voice`), `only` one of them when given (spec R4.3). A sealed card's face is not drawn
/// again: only the voice, whatever `only` says (A4).
pub fn want_of(card: Option<&Value>, only: Option<&str>) -> Vec<&'static str> {
    if card.is_some_and(|c| c["status"] == "sealed") {
        return vec!["voice"];
    }
    match only {
        Some("face") => vec!["face"],
        Some("voice") => vec!["voice"],
        _ => vec!["face", "voice"],
    }
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v[k].as_str().map(str::trim).filter(|s| !s.is_empty())
}

/// An RFC 3339 time as people read it, `2026-12-31 10:20`, in its own offset; anything else as it is.
fn when(at: &str) -> String {
    DateTime::parse_from_rfc3339(at).map_or_else(|_| at.to_string(), |t| t.format("%Y-%m-%d %H:%M").to_string())
}

/// A list of the sheet: after the label on one line, one item a line below it; "没有记录" when there are none.
fn list(label: &str, items: Vec<String>) -> String {
    if items.is_empty() {
        return format!("- {label}：没有记录\n");
    }
    let mut out = format!("- {label}：\n");
    for i in items {
        out += &format!("  - {i}\n");
    }
    out
}

/// The task sheet (spec R5.3) for the Host `name` on `device`, started by the owner `at`: who it is from `params` (what
/// rApp keeps, spec R4.1; what it does not keep is said so, never made up), the owner's `note`, and the items `want`ed.
pub fn task_md(name: &str, device: &str, at: &str, params: &Value, note: Option<&str>, want: &[&str]) -> String {
    let since = text(params, "since").unwrap_or("没有记录");
    let call = text(params, "call").unwrap_or("没有记录");
    let duties: Vec<String> = params["duties"].as_array().map(|a| {
        a.iter().filter_map(|d| {
            let id = text(d, "id").or(text(d, "title"))?;
            Some(match text(d, "does") { Some(does) => format!("{id}：{does}"), None => id.to_string() })
        }).collect()
    }).unwrap_or_default();
    let services: Vec<String> = params["services"].as_array().map(|a| {
        a.iter().filter_map(|s| {
            let head = match (text(s, "title"), text(s, "name")) {
                (Some(t), Some(n)) => format!("{t}（{n}）"),
                (Some(x), None) | (None, Some(x)) => x.to_string(),
                (None, None) => return None,
            };
            Some(match text(s, "does") { Some(does) => format!("{head}：{does}"), None => head })
        }).collect()
    }).unwrap_or_default();
    let note = note.map(str::trim).filter(|n| !n.is_empty()).unwrap_or("没有");
    let mut items = String::new();
    let mut n = 0;
    for w in want {
        n += 1;
        match *w {
            "face" => items += &format!("{n}. **三个长相候选**：照 rapp-host-face 技能起草身份卡（rapp host face draft），在名录里找有画图职责的 Host，请他画三张半身像交上来（rapp host face candidates）。\n"),
            _ => items += &format!("{n}. **三段声音候选**：写一句声音描述（性别呈现、年纪、音色、语速、气质，一句话，说标准普通话）。在名录里找管“念字”服务的 Host，把描述和下面这句参考句发给他，请他用合成服务造三段交上来（rapp host face voices）。\n   参考句：{}\n", ref_text(name)),
        }
    }
    let what = match (want.contains(&"face"), want.contains(&"voice")) {
        (true, true) => "长相和声音",
        (true, false) => "长相",
        _ => "声音",
    };
    format!(
        "# 入职任务单：{name}（设备 {device}）\n\n东家 {at} 在圆桌里发起。**你自己安排：找谁画、找谁造声音，你看名录自己定。**\n\n\
## 你是谁（rApp 里现有的）\n- 入职日：{since}　东家怎么称呼：{call}\n{duties}{services}\n\
## 东家补充的\n{note}\n\n\
## 要交的\n{items}\n\
## 做完怎么说\n\
- 要交的都齐了：rapp emit ask --key {key} \"我的{what}候选好了，请到圆桌挑。\"\n\
- 有一项 30 分钟还没找到人做、或者对方做不了：同一个 key 发一句，说清缺哪一项、卡在谁那里。先好的那一项照样可以先请东家挑。\n\
- 每换一个阶段，在话里说一句现在在等谁（东家在圆桌里看得到你最后这句）。\n\n\
## 规矩\n\
- 你不替东家挑，也不替东家点任何东西。\n\
- 声音只能由合成服务按描述造。不拿任何人的录音，不找别的办法出声音。\n\
- 和在座各位要分得开：主色、发型照技能里的规矩；声音太像谁，合成服务会标出来，换一句描述重出。\n\
- 东家说“再来三个”时会带一句话，照那句话改描述，只重出他说的那一项。\n",
        at = when(at),
        duties = list("职责", duties),
        services = list("能用的服务和工具", services),
        key = key(device),
    )
}

/// Whether the time `t` is not older than `since` (both RFC 3339, compared as instants). No `since`: yes; a time that
/// cannot be read against one: no.
fn not_older(t: &Value, since: &Value) -> bool {
    let Some(since) = since.as_str() else { return true };
    let read = |v: &str| DateTime::parse_from_rfc3339(v).ok();
    matches!((t.as_str().and_then(read), read(since)), (Some(t), Some(s)) if t >= s)
}

/// How far one half (`face` or `voice`) of an onboarding is: `done` (the owner picked, not before they last asked for
/// three more), `candidates` (there are some, come after the owner last asked for three more), or `none`.
pub fn half_of(rec: &Value, which: &str, card: Option<&Value>, voice: Option<&Value>) -> &'static str {
    let again = &rec["again"][which];
    if which == "face" {
        match card.and_then(|c| c["status"].as_str()) {
            Some("picked" | "sheets" | "sealed") if not_older(&card.map_or(Value::Null, |c| c["picked"]["at"].clone()), again) => "done",
            Some("candidates") if not_older(&card.map_or(Value::Null, |c| c["candidates_by"]["at"].clone()), again) => "candidates",
            _ => "none",
        }
    } else {
        match super::face::voice::status(voice) {
            "picked" if not_older(&voice.map_or(Value::Null, |v| v["picked"]["at"].clone()), again) => "done",
            "candidates" if not_older(&voice.map_or(Value::Null, |v| v["candidates_at"].clone()), again) => "candidates",
            _ => "none",
        }
    }
}

fn wanted(rec: &Value) -> Vec<&str> {
    rec["want"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

/// The state of an onboarding (spec R5.5): `none` with no record; `done` when every half wanted is picked;
/// `waiting_owner` when one has candidates not yet picked; else the record's own, `queued` or `sent`.
pub fn state_of(rec: Option<&Value>, card: Option<&Value>, voice: Option<&Value>) -> &'static str {
    let Some(rec) = rec else { return "none" };
    let halves: Vec<&str> = wanted(rec).iter().map(|w| half_of(rec, w, card, voice)).collect();
    if !halves.is_empty() && halves.iter().all(|h| *h == "done") {
        return "done";
    }
    if halves.contains(&"candidates") {
        return "waiting_owner";
    }
    if rec["state"] == "sent" {
        "sent"
    } else {
        "queued"
    }
}

/// When the sheet was sent, in ms: `sent_at_ms`, else `sent_at` read as RFC 3339.
fn sent_ms(rec: &Value) -> Option<u64> {
    rec["sent_at_ms"].as_u64().or_else(|| {
        let t = DateTime::parse_from_rfc3339(rec["sent_at"].as_str()?).ok()?;
        u64::try_from(t.timestamp_millis()).ok()
    })
}

/// Whether rApp says the nudge line now (spec R5.6): the sheet sent an hour ago or more, not nudged before, some half
/// wanted with neither candidates nor a pick, and nothing heard from the Host since it was sent.
pub fn needs_nudge(rec: &Value, card: Option<&Value>, voice: Option<&Value>, now_ms: u64, host_spoke_since_sent: bool) -> bool {
    rec["state"] == "sent"
        && rec["reminded"] != true
        && !host_spoke_since_sent
        && sent_ms(rec).is_some_and(|t| t.saturating_add(NUDGE_AFTER_MS) <= now_ms)
        && wanted(rec).iter().any(|w| half_of(rec, w, card, voice) == "none")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(status: &str) -> Value {
        json!({"id": "hf-abcdefgh", "device": "278612169", "status": status, "candidates_by": {"by": "785642303", "at": "2026-12-31T11:00:00+09:00"}})
    }

    fn voice(status: &str) -> Value {
        json!({"status": status, "version": 1, "candidates_at": "2026-12-31T11:30:00+09:00", "candidates": [{"n": 1}]})
    }

    #[test]
    fn sealed_wants_only_the_voice() {
        assert_eq!(want_of(None, None), ["face", "voice"]);
        assert_eq!(want_of(Some(&card("draft")), None), ["face", "voice"]);
        assert_eq!(want_of(Some(&card("candidates")), Some("face")), ["face"]);
        assert_eq!(want_of(None, Some("voice")), ["voice"]);
        assert_eq!(want_of(Some(&card("sealed")), None), ["voice"]);
        assert_eq!(want_of(Some(&card("sealed")), Some("face")), ["voice"], "a sealed face is not drawn again");
        assert_eq!(want_of(Some(&card("sealed")), Some("voice")), ["voice"]);
    }

    fn params() -> Value {
        json!({"since": "2026-12-30", "call": "峻哥", "harness": "claude",
            "duties": [{"id": "draw", "title": "画一身", "does": "给各位画定妆稿"}, {"id": "patrol", "does": "看着几台机器"}],
            "services": [{"name": "rapp-tts", "title": "念字", "does": "按描述造声音"}]})
    }

    #[test]
    fn task_has_everything() {
        let at = "2026-12-31T10:20:00+09:00";
        let t = task_md("小静", "278612169", at, &params(), Some("活泼一点，别太像小布"), &["face", "voice"]);
        for must in [
            "# 入职任务单：小静（设备 278612169）",
            "东家 2026-12-31 10:20 在圆桌里发起。**你自己安排：找谁画、找谁造声音，你看名录自己定。**",
            "## 你是谁（rApp 里现有的）",
            "- 入职日：2026-12-30　东家怎么称呼：峻哥",
            "  - draw：给各位画定妆稿",
            "  - patrol：看着几台机器",
            "  - 念字（rapp-tts）：按描述造声音",
            "## 东家补充的\n活泼一点，别太像小布\n",
            "1. **三个长相候选**：照 rapp-host-face 技能起草身份卡（rapp host face draft）",
            "2. **三段声音候选**：写一句声音描述",
            "   参考句：你好，我是小静。今天的活我接了，做完第一时间告诉你。有拿不准的地方，我会先来问。",
            "rapp emit ask --key onboard:278612169 \"我的长相和声音候选好了，请到圆桌挑。\"",
            "- 你不替东家挑，也不替东家点任何东西。",
            "- 东家说“再来三个”时会带一句话，照那句话改描述，只重出他说的那一项。",
        ] {
            assert!(t.contains(must), "{must}\n---\n{t}");
        }
        // Nothing kept: said so, nothing made up.
        let t = task_md("托尼 A", "591813612", at, &json!({}), None, &["face", "voice"]);
        for must in ["- 入职日：没有记录　东家怎么称呼：没有记录", "- 职责：没有记录", "- 能用的服务和工具：没有记录", "## 东家补充的\n没有\n"] {
            assert!(t.contains(must), "{must}\n---\n{t}");
        }
        assert!(!t.contains("  - "), "{t}");
        // One half only: that item, numbered 1; the reference line only with the voice.
        let t = task_md("小布", "183996212", at, &params(), Some("  "), &["voice"]);
        assert!(t.contains("1. **三段声音候选**") && t.contains("参考句：你好，我是小布。"), "{t}");
        assert!(!t.contains("三个长相候选") && !t.contains("2. "), "{t}");
        assert!(t.contains("\"我的声音候选好了，请到圆桌挑。\""), "{t}");
        assert!(t.contains("## 东家补充的\n没有\n"), "blank is none: {t}");
        let t = task_md("小布", "183996212", at, &params(), None, &["face"]);
        assert!(t.contains("1. **三个长相候选**") && !t.contains("参考句") && !t.contains("三段声音候选"), "{t}");
        assert!(t.contains("\"我的长相候选好了，请到圆桌挑。\""), "{t}");
    }

    fn rec(state: &str) -> Value {
        json!({"state": state, "want": ["face", "voice"], "at": "2026-12-31T10:20:00+09:00", "sent_at_ms": 1_000_000})
    }

    #[test]
    fn states_walk() {
        assert_eq!(state_of(None, Some(&card("candidates")), None), "none", "no task, no state");
        assert_eq!(state_of(Some(&rec("queued")), None, None), "queued");
        assert_eq!(state_of(Some(&rec("sent")), Some(&card("draft")), None), "sent");
        assert_eq!(state_of(Some(&rec("sent")), Some(&card("candidates")), None), "waiting_owner");
        assert_eq!(state_of(Some(&rec("sent")), None, Some(&voice("candidates"))), "waiting_owner");
        assert_eq!(state_of(Some(&rec("sent")), Some(&card("picked")), None), "sent", "the face picked, the voice not come");
        assert_eq!(state_of(Some(&rec("sent")), Some(&card("picked")), Some(&voice("candidates"))), "waiting_owner");
        for face in ["picked", "sheets", "sealed"] {
            assert_eq!(state_of(Some(&rec("sent")), Some(&card(face)), Some(&voice("picked"))), "done", "{face}");
        }
        let only = json!({"state": "sent", "want": ["voice"]});
        assert_eq!(state_of(Some(&only), Some(&card("sealed")), Some(&voice("candidates"))), "waiting_owner");
        assert_eq!(state_of(Some(&only), Some(&card("draft")), Some(&voice("picked"))), "done", "only the voice wanted: the voice picked is all");
        assert_eq!(state_of(Some(&only), None, Some(&voice("picked"))), "done");
    }

    #[test]
    fn again_hides_the_old_candidates() {
        let mut r = rec("sent");
        r["again"] = json!({"face": "2026-12-31T12:00:00+09:00"});
        assert_eq!(state_of(Some(&r), Some(&card("candidates")), None), "sent", "the candidates before the owner's again do not count");
        assert_eq!(state_of(Some(&r), Some(&card("candidates")), Some(&voice("candidates"))), "waiting_owner", "the voice was not asked again");
        let mut newer = card("candidates");
        newer["candidates_by"]["at"] = json!("2026-12-31T12:30:00+09:00");
        assert_eq!(state_of(Some(&r), Some(&newer), None), "waiting_owner");
        newer["candidates_by"]["at"] = json!("2026-12-31T03:00:00Z");
        assert_eq!(state_of(Some(&r), Some(&newer), None), "waiting_owner", "the same hour, told in UTC: not older");
        newer["candidates_by"]["at"] = json!("2026-12-31T02:59:59Z");
        assert_eq!(state_of(Some(&r), Some(&newer), None), "sent");
        r["again"]["voice"] = json!("2026-12-31T12:00:00+09:00");
        assert_eq!(state_of(Some(&r), None, Some(&voice("candidates"))), "sent");
        let (mut c, mut v) = (card("picked"), voice("picked"));
        c["picked"] = json!({"n": 1, "at": "2026-12-31T12:10:00+09:00"});
        v["picked"] = json!({"n": 1, "at": "2026-12-31T12:10:00+09:00", "by": "owner"});
        assert_eq!(state_of(Some(&r), Some(&c), Some(&v)), "done", "picked after the owner asked again");
        let mut v = voice("candidates");
        v["candidates_at"] = json!("2026-12-31T12:00:00+09:00");
        assert_eq!(state_of(Some(&r), None, Some(&v)), "waiting_owner", "the same time counts");
    }

    #[test]
    fn a_pick_before_again_is_not_done() {
        let mut r = rec("sent");
        let mut v = voice("picked");
        v["picked"] = json!({"n": 1, "at": "2026-12-31T12:00:00+09:00", "by": "owner"});
        let mut c = card("picked");
        c["picked"] = json!({"n": 2, "at": "2026-12-31T12:00:00+09:00"});
        assert_eq!((half_of(&r, "voice", None, Some(&v)), half_of(&r, "face", Some(&c), None)), ("done", "done"), "never asked again");
        r["again"] = json!({"voice": "2026-12-31T13:00:00+09:00", "face": "2026-12-31T13:00:00+09:00"});
        assert_eq!(half_of(&r, "voice", None, Some(&v)), "none", "the owner asked for another voice after picking");
        assert_eq!(half_of(&r, "face", Some(&c), None), "none");
        assert_eq!(state_of(Some(&r), Some(&c), Some(&v)), "sent");
        r["again"] = json!({"voice": "2026-12-31T12:00:00+09:00", "face": "2026-12-31T02:00:00Z"});
        assert_eq!((half_of(&r, "voice", None, Some(&v)), half_of(&r, "face", Some(&c), None)), ("done", "done"), "the pick not older than the again");
        // Asked again, the new round came, then picked: done.
        v["picked"]["at"] = json!("2026-12-31T14:00:00+09:00");
        r["again"]["voice"] = json!("2026-12-31T13:00:00+09:00");
        assert_eq!(half_of(&r, "voice", None, Some(&v)), "done");
        assert!(needs_nudge(&json!({"state": "sent", "want": ["voice"], "sent_at_ms": 1, "again": {"voice": "2026-12-31T13:00:00+09:00"}}), None, Some(&json!({"status": "picked", "picked": {"at": "2026-12-31T12:00:00+09:00"}})), u64::MAX, false), "nothing come since the again");
    }

    #[test]
    fn nudge_once() {
        let hour = 60 * 60 * 1000;
        let r = rec("sent");
        assert!(!needs_nudge(&r, None, None, 1_000_000 + hour - 1, false), "not yet an hour");
        assert!(needs_nudge(&r, None, None, 1_000_000 + hour, false));
        assert!(needs_nudge(&r, Some(&card("candidates")), None, 1_000_000 + hour, false), "the voice has not come");
        assert!(!needs_nudge(&r, Some(&card("candidates")), Some(&voice("candidates")), 1_000_000 + hour, false), "both have come");
        assert!(!needs_nudge(&r, Some(&card("picked")), Some(&voice("picked")), 1_000_000 + hour, false));
        assert!(!needs_nudge(&r, None, None, 1_000_000 + hour, true), "the Host spoke");
        assert!(!needs_nudge(&rec("queued"), None, None, 1_000_000 + hour, false), "not sent yet");
        let mut once = rec("sent");
        once["reminded"] = json!(true);
        assert!(!needs_nudge(&once, None, None, 1_000_000 + 5 * hour, false), "only once");
        let only = json!({"state": "sent", "want": ["face"], "sent_at_ms": 1_000_000});
        assert!(!needs_nudge(&only, Some(&card("candidates")), None, 1_000_000 + hour, false), "the voice is not wanted");
        let no_time = json!({"state": "sent", "want": ["face"]});
        assert!(!needs_nudge(&no_time, None, None, u64::MAX, false), "no time it was sent: no nudge");
    }

    #[test]
    fn the_lines() {
        assert_eq!(START_LINE, "入职：东家给你发了入职任务单。运行 rapp host onboard task 读它，照 rapp-host-face 技能做。");
        assert_eq!(again_line("face", "头发再短一点"), "入职：东家要长相再来三个：头发再短一点");
        assert_eq!(again_line("voice", "低一点"), "入职：东家要声音再来三个：低一点");
        assert_eq!(again_line("face", " "), "入职：东家要长相再来三个");
        assert_eq!(nudge_line("小静"), "入职任务单发出去 60 分钟了，小静还没有回话。");
        assert_eq!(ref_text("小静"), "你好，我是小静。今天的活我接了，做完第一时间告诉你。有拿不准的地方，我会先来问。");
        assert_eq!(key("278612169"), "onboard:278612169");
        assert_eq!(NOTE_MAX, 500);
    }
}
