//! The group chat (round-table spec 2026-12-22 §7.3, §5.7; plan Task 19): the chats of every Host on duty in one, by time,
//! each line marked with whose chat it is in, and the suggestions other Hosts put in (`notes`). Nothing of it is kept but
//! the suggestions; a Host whose device is offline is not in it.

use super::fetch::{self, Dev};
use super::notes;
use crate::state::State;
use rapp_net::line::{err, ok};
use serde_json::{json, Value};
use std::sync::Arc;

/// How many lines `chat_log {all}` gives without `limit`.
pub const ALL_DEFAULT: usize = 40;

/// One Host's chat, as the group chat takes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub device: String,
    pub device_name: String,
    /// The Host's name, and its terminal's id.
    pub name: String,
    pub term: String,
    /// `Row::to_json` of its rows.
    pub rows: Vec<Value>,
}

fn bare(term: &str) -> &str {
    term.trim_start_matches("term:pty:")
}

/// Whether `who` (a turn's `who`, in the chat of `log`) is the Host of `p`: a rApp terminal of its device (`device` none:
/// the device of `log`), its terminal, or one called by its name (it may have opened another one since).
pub fn is_from(who: &Value, log: &Part, p: &Part) -> bool {
    if who["kind"] != "term" {
        return false;
    }
    let device = who["device"].as_str().unwrap_or(&log.device);
    if device != p.device || p.name.is_empty() {
        return false;
    }
    let label = who["label"].as_str().unwrap_or_default();
    who["num"].as_str().is_some_and(|n| !p.term.is_empty() && bare(n) == bare(&p.term)) || label == p.name || label.ends_with(&format!(" {}", p.name))
}

/// The lines of the group chat: the turns of each of `parts` with `device`, `device_name`, `name` (whose chat), and
/// `from_host` (`{device, name}`) when another of them said it; and `notes` (`kind` `note`). By time, the last `limit`, and
/// whether there were more. `pair` (two device ids): only what one of the two said to the other, and no notes.
pub fn merge(parts: &[Part], notes: Vec<Value>, pair: Option<(&str, &str)>, limit: usize) -> (Vec<Value>, bool) {
    let mut out: Vec<Value> = Vec::new();
    for log in parts {
        for r in log.rows.iter().filter(|r| r["kind"] == "turn") {
            let mut r = r.clone();
            (r["device"], r["device_name"], r["name"]) = (json!(log.device), json!(log.device_name), json!(log.name));
            let from = parts.iter().find(|p| p.device != log.device && is_from(&r["who"], log, p));
            if let Some(p) = from {
                r["from_host"] = json!({"device": p.device, "name": p.name});
            }
            if let Some((a, b)) = pair {
                let by = from.map(|p| p.device.as_str());
                if !(log.device == a && by == Some(b) || log.device == b && by == Some(a)) {
                    continue;
                }
            }
            out.push(r);
        }
    }
    if pair.is_none() {
        out.extend(notes);
    }
    out.sort_by_key(|r| r["at"].as_u64().unwrap_or(0));
    to_everyone(&mut out);
    let more = out.len() > limit;
    let mut out = out.split_off(out.len().saturating_sub(limit));
    // One whose first line was cut off shows its words itself.
    for i in 0..out.len() {
        if out[i]["again"] == true && !out[..i].iter().any(|r| r["to_all"] == true && r["again"] != true && r["text"] == out[i]["text"]) {
            if let Some(o) = out[i].as_object_mut() {
                o.remove("again");
            }
        }
    }
    (out, more)
}

/// How far apart in time one line said to everyone may be in two chats (the clocks of two devices, and the time it took).
const ALL_SLACK: u64 = 120;

/// say-all: a line said to everyone (`chat_say {all}`) is a turn in each one's chat. Each of those, by time, is marked
/// `to_all`, its words without the lines rApp put after them ([`super::bare_words`]); the first of them has whom it went
/// `to` (`[{device, name}]`), and those after it, the same words by the same one not long after in another chat, are
/// `again`: shown for their answers only, so the words are there once.
fn to_everyone(rows: &mut [Value]) {
    // Who said it, its words, the row of the first, and when the last was.
    let mut open: Vec<(String, String, usize, u64)> = vec![];
    for i in 0..rows.len() {
        let Some(t) = rows[i]["text"].as_str().filter(|_| rows[i]["kind"] == "turn") else { continue };
        let (words, all) = super::bare_words(t);
        if !all {
            continue;
        }
        let words = words.to_string();
        let by = match rows[i]["from_host"]["device"].as_str() {
            Some(d) => format!("host:{d}"),
            None => rows[i]["who"].to_string(),
        };
        let (at, dev) = (rows[i]["at"].as_u64().unwrap_or(0), rows[i]["device"].clone());
        let to = json!({"device": dev, "name": rows[i]["name"]});
        (rows[i]["to_all"], rows[i]["text"]) = (json!(true), json!(words));
        let hit = open.iter().position(|(b, w, first, last)| {
            *b == by && *w == words && at.saturating_sub(*last) <= ALL_SLACK && !rows[*first]["to"].as_array().is_some_and(|a| a.iter().any(|t| t["device"] == dev))
        });
        match hit {
            Some(n) => {
                open[n].3 = at;
                rows[i]["again"] = json!(true);
                if let Some(a) = rows[open[n].2]["to"].as_array_mut() {
                    a.push(to);
                }
            }
            None => {
                rows[i]["to"] = json!([to]);
                open.push((by, words, i, at));
            }
        }
    }
}

/// The note `n` as a line of the group chat; `devs` names its device.
pub fn note_row(n: &notes::Note, devs: &[Dev]) -> Value {
    let mut v = n.to_json();
    v["kind"] = json!("note");
    v["device_name"] = json!(devs.iter().find(|d| d.id == n.device).map(|d| d.name.clone()));
    v
}

/// What of `sent` (`[{device, text, sent_at}]`) went to `device`, for `deliver::mark`.
pub fn sent_to(sent: &Value, device: &str) -> Value {
    json!(sent.as_array().into_iter().flatten().filter(|s| s["device"] == device).cloned().collect::<Vec<_>>())
}

/// `chat_log {"all": true, "limit"?, "pair"?: [a, b], "sent"?: [{device, text, sent_at}]}`.
pub async fn log(state: &Arc<State>, cmd: &Value) -> Value {
    let limit = cmd["limit"].as_u64().map_or(ALL_DEFAULT, |n| (n as usize).clamp(1, super::LOG_MAX));
    let pair = match &cmd["pair"] {
        Value::Null => None,
        Value::Array(a) if a.len() == 2 => {
            let mut ids = vec![];
            for w in a {
                let Some(d) = w.as_str().and_then(|w| fetch::device(state, w)) else { return err("unknown device") };
                ids.push(d.id);
            }
            if ids[0] == ids[1] {
                return err("usage");
            }
            Some((ids[0].clone(), ids[1].clone()))
        }
        _ => return err("usage"),
    };
    let mut devs = fetch::devices(state);
    let ask = |devs: &[fetch::Dev]| -> Vec<_> {
        devs.iter()
            .cloned()
            .map(|d| {
                let state = state.clone();
                tokio::spawn(async move { super::find(&state, d).await })
            })
            .collect()
    };
    let mut asks = ask(&devs);
    let (s, _) = super::load(state).await;
    // A seat whose device is not in the list but can be asked (chat-unknown), as chat_ls has it.
    let more = fetch::seated(state, &devs, &s.seats, |id| s.names.get(id).map(|n| n.1.clone()));
    asks.extend(ask(&more));
    devs.extend(more);
    let mut found = Vec::new();
    for a in asks {
        if let Ok(f) = a.await {
            found.push(f);
        }
    }
    // What each waits for the owner to decide (有话说, as chat_ls has it).
    let events = super::asks::events(state, super::now()).await.unwrap_or_default();
    // Seated first, nearest first; then the rest as found.
    found.sort_by_key(|f| s.seats.iter().position(|id| id == &f.dev.id).unwrap_or(usize::MAX));
    let (mut parts, mut hosts, mut offline) = (vec![], vec![], vec![]);
    for f in &found {
        match &f.row {
            Ok(Some(row)) => {
                let mut rows: Vec<Value> = f.rows.iter().map(super::turns::Row::to_json).collect();
                super::deliver::mark(&mut rows, &sent_to(&cmd["sent"], &f.dev.id));
                let seat = s.seats.iter().position(|id| id == &f.dev.id);
                let e = super::entry(f, seat, &s, &json!({}), &events, &devs);
                hosts.push(json!({"device": e["device"], "device_name": e["device_name"], "name": e["name"], "term": e["term"], "status": e["status"],
                    "ask": e["ask"], "seat": e["seat"], "honor": e["honor"], "lead": e["lead"], "old_device": e["old_device"]}));
                parts.push(Part {
                    device: f.dev.id.clone(),
                    device_name: f.dev.name.clone(),
                    name: row["name"].as_str().unwrap_or_default().to_string(),
                    term: row["id"].as_str().unwrap_or_default().to_string(),
                    rows,
                });
            }
            Ok(None) => {}
            Err(_) => {
                // A device that never had a Host is not missed; one whose Host was seen is.
                if let Some(c) = fetch::cached(&state.home, &f.dev.id) {
                    offline.push(json!({"device": f.dev.id, "device_name": f.dev.name, "name": c.name, "stale_at": c.at}));
                }
            }
        }
    }
    let (note_rows, notes_are) = match pair {
        Some(_) => (vec![], "ok"),
        None => {
            let (n, how) = notes::load(state).await;
            (n.iter().map(|n| note_row(n, &devs)).collect(), how)
        }
    };
    let (rows, more) = merge(&parts, note_rows, pair.as_ref().map(|(a, b)| (a.as_str(), b.as_str())), limit);
    let lead = s.lead().map(String::from);
    let lead_name = lead.as_deref().and_then(|l| parts.iter().find(|p| p.device == l)).map(|p| p.name.clone());
    ok(json!({"all": true, "rows": rows, "more": more, "hosts": hosts, "offline": offline, "lead": lead, "lead_name": lead_name,
        "honor": s.honor(), "notes": notes_are, "pair": pair.map(|(a, b)| vec![a, b])}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(at: u64, who: Value, text: &str) -> Value {
        json!({"kind": "turn", "at": at, "who": who, "text": text, "answer": null, "asked": [], "key": "k"})
    }

    fn me() -> Value {
        json!({"kind": "me"})
    }

    fn part(device: &str, name: &str, term: &str, rows: Vec<Value>) -> Part {
        Part { device: device.into(), device_name: format!("{device}-机"), name: name.into(), term: term.into(), rows }
    }

    /// 小布 on m4, 小红B on mini, 森·太一 on mac2. 小布 sent 小红B a line; mac2's own crew sent 森·太一 one.
    fn three() -> Vec<Part> {
        vec![
            part("m4", "小布", "term:pty:4", vec![turn(100, me(), "周报什么时候好？"), json!({"kind": "new", "at": 150, "why": "clear"}), turn(400, me(), "好")]),
            part("mini", "小红B", "term:pty:7", vec![turn(200, json!({"kind": "term", "device": "m4", "label": "m4-机 小布", "num": "term:pty:4"}), "东家问周报什么时候好。")]),
            part("mac2", "森·太一", "term:pty:9", vec![
                turn(300, json!({"kind": "term", "device": null, "label": "小弟", "num": "term:pty:2"}), "做完了"),
                turn(350, me(), "发版前要先跑门禁吗"),
            ]),
        ]
    }

    #[test]
    fn all_merges_by_time_with_names() {
        let note = json!({"kind": "note", "id": "mini-1", "at": 320, "device": "mini", "name": "小红B", "text": "登录那件事也写上"});
        let (rows, more) = merge(&three(), vec![note], None, 40);
        assert!(!more);
        let at: Vec<u64> = rows.iter().map(|r| r["at"].as_u64().unwrap()).collect();
        assert_eq!(at, [100, 200, 300, 320, 350, 400], "by time, without the conversation rows");
        assert_eq!((rows[0]["device"].clone(), rows[0]["name"].clone(), rows[0]["device_name"].clone()), (json!("m4"), json!("小布"), json!("m4-机")));
        assert_eq!(rows[1]["from_host"], json!({"device": "m4", "name": "小布"}), "小布 对 小红B");
        assert!(rows[2]["from_host"].is_null(), "its crew is no Host");
        assert_eq!(rows[3]["kind"], "note");
        let (last, more) = merge(&three(), vec![], None, 2);
        assert!(more);
        assert_eq!(last.iter().map(|r| r["at"].as_u64().unwrap()).collect::<Vec<_>>(), [350, 400]);
    }

    /// say-all: a line said to everyone is in each one's chat, once; the group chat has its words once (`to_all`, with whom
    /// it went `to`), and the others' turns of it only for their answers (`again`). The same words said to one are not of
    /// it, nor the same said to everyone again later.
    #[test]
    fn a_line_to_everyone_is_one_line_with_each_answer() {
        let said = format!("大家好\n{}", crate::chat::all_hint(None, true));
        let answered = |at: u64, t: &str| {
            let mut r = turn(at, me(), &said);
            r["answer"] = json!({"at": at + 5, "text": t});
            r
        };
        let parts = vec![
            part("m4", "小布", "term:pty:4", vec![answered(100, "好的")]),
            part("mini", "小红B", "term:pty:7", vec![answered(102, "收到")]),
            part("mac2", "森·太一", "term:pty:9", vec![turn(103, me(), "大家好")]),
        ];
        let (rows, _) = merge(&parts, vec![], None, 40);
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert_eq!((rows[0]["to_all"].clone(), rows[0]["text"].clone(), rows[0]["again"].clone()), (json!(true), json!("大家好"), Value::Null));
        assert_eq!(rows[0]["to"], json!([{"device": "m4", "name": "小布"}, {"device": "mini", "name": "小红B"}]));
        assert_eq!((rows[1]["again"].clone(), rows[1]["device"].clone(), rows[1]["answer"]["text"].clone()), (json!(true), json!("mini"), json!("收到")));
        assert!(rows[2]["to_all"].is_null() && rows[2]["again"].is_null(), "{rows:?}");
        let later = vec![
            part("m4", "小布", "term:pty:4", vec![answered(100, "好的"), answered(1000, "又好")]),
            part("mini", "小红B", "term:pty:7", vec![answered(1001, "又收到")]),
        ];
        let (rows, _) = merge(&later, vec![], None, 40);
        assert_eq!(rows.iter().filter(|r| r["to_all"] == true).count(), 3);
        assert_eq!(rows.iter().filter(|r| r["again"] == true).map(|r| r["at"].as_u64().unwrap()).collect::<Vec<_>>(), [1001]);
    }

    #[test]
    fn pair_keeps_only_the_two() {
        let note = json!({"kind": "note", "at": 250, "device": "mini"});
        let (rows, _) = merge(&three(), vec![note], Some(("mini", "m4")), 40);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["text"], "东家问周报什么时候好。");
        let (rows, _) = merge(&three(), vec![], Some(("m4", "mini")), 40);
        assert_eq!(rows.len(), 1, "either way round");
        assert!(merge(&three(), vec![], Some(("m4", "mac2")), 40).0.is_empty());
    }

    #[test]
    fn a_host_is_known_by_its_name_after_a_new_terminal() {
        let (log, p) = (part("mini", "小红B", "", vec![]), part("m4", "小布", "term:pty:44", vec![]));
        let who = |num: &str, label: &str| json!({"kind": "term", "device": "m4", "label": label, "num": num});
        assert!(is_from(&who("term:pty:44", "m4-机 别名"), &log, &p));
        assert!(is_from(&who("term:pty:4", "m4-机 小布"), &log, &p), "its terminal then");
        assert!(!is_from(&who("term:pty:5", "m4-机 小弟"), &log, &p), "a crew of that device");
        assert!(!is_from(&json!({"kind": "me"}), &log, &p));
        // A source of the device of the chat names no device: one of its own terminals, never another device's Host.
        assert!(!is_from(&json!({"kind": "term", "device": null, "label": "小布", "num": "term:pty:44"}), &log, &p));
    }

    #[test]
    fn sent_lines_go_by_device() {
        let sent = json!([{"device": "a", "text": "x", "sent_at": 1}, {"device": "b", "text": "y", "sent_at": 2}]);
        assert_eq!(sent_to(&sent, "b"), json!([{"device": "b", "text": "y", "sent_at": 2}]));
        assert_eq!(sent_to(&Value::Null, "b"), json!([]));
    }

    #[test]
    fn a_note_row_names_its_device() {
        let n = notes::Note { id: "m4-1".into(), at: 5, device: "m4".into(), name: "小布".into(), text: "x".into() };
        let devs = [Dev { id: "m4".into(), name: "m4 的名字".into(), local: false }];
        let v = note_row(&n, &devs);
        assert_eq!((v["kind"].clone(), v["device_name"].clone(), v["text"].clone()), (json!("note"), json!("m4 的名字"), json!("x")));
    }
}
