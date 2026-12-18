use serde_json::{json, Map, Value};
use std::collections::HashMap;

const MSG_MAX: usize = 500;

/// What one live session says now; `key` is what makes a change news.
#[derive(Clone)]
struct Row {
    /// What makes a new event: the state, the question's `seq` while blocked, whether it is the Host Agent terminal, and why
    /// its shell waits for the person (a reminder for them).
    key: (String, u64, bool, Option<String>),
    body: Map<String, Value>,
}

/// Compares the terminal worker's session lists, one after the other.
#[derive(Default)]
pub struct Diff {
    seen: Option<HashMap<String, Row>>,
}

fn put(m: &mut Map<String, Value>, k: &str, v: Option<&Value>) {
    if let Some(v) = v.filter(|v| !v.is_null()) {
        m.insert(k.into(), v.clone());
    }
}

/// What the program says. OpenCode and dsh-tui report the same words for every question (dsh-tui for every turn too):
/// what was read off its screen instead, or nothing.
fn message(ps: &Map<String, Value>) -> Option<String> {
    // What "Always allow" would allow is not what it asks: the command is.
    if let Some(ask) = ps.get("ask").filter(|a| a.is_object()) {
        let text = if ask["kind"] == "scope" { &ask["of"] } else { &ask["text"] };
        return text.as_str().map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    let msg = ps.get("msg")?.as_str()?;
    let fixed = match ps.get("app").and_then(Value::as_str) {
        Some("opencode") => matches!(msg, "Permission needs input" | "Input needs response"),
        Some("dsh") => DSH_FIXED.contains(&msg),
        _ => false,
    };
    (!fixed).then(|| msg.to_string())
}

/// What dsh-tui 0.3.0-rc.3 reports while it works and while it waits, in English and in Chinese.
const DSH_FIXED: [&str; 4] = ["Working…", "Waiting for your input…", "运行中…", "等待你的输入…"];

fn rows(list: &Value) -> Vec<(String, Row)> {
    let mut out = vec![];
    for r in list["terms"].as_array().into_iter().flatten() {
        if r["dead"].as_bool().unwrap_or(false) {
            continue;
        }
        // Only what a program says makes a session: a shell that waits for the person (`need`) is none by itself.
        let Some(id) = r["id"].as_str() else { continue };
        let Some(ps) = r["ps"].as_object() else { continue };
        let Some(state) = ps.get("state").and_then(Value::as_str) else { continue };
        // Why its shell waits for the person, on a row that is a session anyway.
        let need = r["need"].as_str().filter(|n| !n.is_empty()).map(|n| n.chars().take(MSG_MAX).collect::<String>());
        // The question's own: `seq` also moves while it only shows something else of the same one.
        let seq = ps.get("asked").and_then(Value::as_u64).or_else(|| ps.get("seq")?.as_u64()).unwrap_or(0);
        let since = ps.get("since").and_then(Value::as_u64).unwrap_or(0);
        let host_agent = r["host_agent"] == true;
        let mut b = Map::new();
        b.insert("session".into(), json!(id));
        b.insert("name".into(), r.get("name").cloned().unwrap_or_else(|| json!("")));
        put(&mut b, "title", r.get("title"));
        put(&mut b, "fg", r.get("fg"));
        put(&mut b, "host", r.get("host"));
        if host_agent {
            b.insert("host_agent".into(), json!(true));
        }
        // Which model the AI CLI in front runs on: with every report of the row, but no news by itself.
        put(&mut b, "ai", r.get("ai").filter(|a| a.is_object()));
        if let Some(n) = &need {
            b.insert("need".into(), json!(n));
        }
        b.insert("state".into(), json!(state));
        put(&mut b, "kind", ps.get("kind"));
        put(&mut b, "app", ps.get("app"));
        if let Some(msg) = message(ps) {
            b.insert("msg".into(), json!(msg.chars().take(MSG_MAX).collect::<String>()));
        }
        b.insert("seq".into(), json!(seq));
        b.insert("since".into(), json!(since));
        let key = (state.to_string(), if state == "blocked" { seq } else { 0 }, host_agent, need);
        out.push((id.to_string(), Row { key, body: b }));
    }
    out
}

impl Diff {
    /// The first list is only remembered (empty answer); after that, the event bodies (`t` and fields).
    pub fn feed(&mut self, list: &Value, _at: u64) -> Vec<Value> {
        let now = rows(list);
        let mut events = vec![];
        if let Some(was) = &self.seen {
            for (id, row) in &now {
                if was.get(id).is_none_or(|w| w.key != row.key) {
                    let mut m = Map::new();
                    m.insert("t".into(), json!("state"));
                    m.extend(row.body.clone());
                    events.push(Value::Object(m));
                }
            }
            let mut gone: Vec<&String> = was.keys().filter(|k| !now.iter().any(|(i, _)| i == *k)).collect();
            gone.sort();
            for id in gone {
                events.push(json!({"t":"gone","session":id}));
            }
        }
        self.seen = Some(now.into_iter().collect());
        events
    }

    /// One item per live session, with the latest values.
    pub fn snap(&self) -> Vec<Value> {
        let mut v: Vec<&Row> = self.seen.iter().flat_map(|m| m.values()).collect();
        v.sort_by(|a, b| a.body["session"].as_str().cmp(&b.body["session"].as_str()));
        v.into_iter().map(|r| Value::Object(r.body.clone())).collect()
    }

    pub fn ready(&self) -> bool {
        self.seen.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(rows: Vec<Value>) -> Value {
        json!({"terms": rows, "hosts": []})
    }
    fn row(state: &str, seq: u64) -> Value {
        json!({"id":"t1","name":"a","dead":false,"ps":{"state":state,"seq":seq,"since":5}})
    }

    #[test]
    fn the_first_list_is_no_change() {
        let mut d = Diff::default();
        assert!(!d.ready());
        assert!(d.feed(&list(vec![row("idle", 0)]), 1).is_empty());
        assert!(d.ready());
        assert_eq!(d.snap().len(), 1);
    }

    #[test]
    fn the_host_agent_terminal_says_so() {
        let mut d = Diff::default();
        let mut host = row("idle", 0);
        host["host_agent"] = json!(true);
        let mut other = row("idle", 0);
        other["id"] = json!("t2");
        d.feed(&list(vec![host, other]), 1);
        let snap = d.snap();
        let of = |id: &str| snap.iter().find(|r| r["session"] == id).unwrap().clone();
        assert_eq!(of("t1")["host_agent"], true);
        assert!(of("t2").get("host_agent").is_none(), "{snap:?}");
        // Marked or unmarked with no other change: news at once.
        let mut host = row("idle", 0);
        host["host_agent"] = json!(true);
        let mut d = Diff::default();
        d.feed(&list(vec![row("idle", 0)]), 1);
        let got = d.feed(&list(vec![host]), 2);
        assert_eq!((got.len(), &got[0]["host_agent"]), (1, &json!(true)), "{got:?}");
        let got = d.feed(&list(vec![row("idle", 0)]), 3);
        assert!(got.len() == 1 && got[0].get("host_agent").is_none(), "{got:?}");
    }

    #[test]
    fn the_model_goes_with_the_row_but_is_no_news() {
        let mut d = Diff::default();
        let mut r = row("idle", 0);
        r["ai"] = json!({"prog": "claude", "model": "claude-opus-5-5", "effort": "high"});
        d.feed(&list(vec![r.clone()]), 1);
        assert_eq!(d.snap()[0]["ai"], r["ai"]);
        // Another model alone: no event, the snapshot has it.
        r["ai"]["model"] = json!("claude-sonnet-5-5");
        assert!(d.feed(&list(vec![r.clone()]), 2).is_empty());
        assert_eq!(d.snap()[0]["ai"]["model"], "claude-sonnet-5-5");
        // With a new state, the event carries it.
        let mut working = r.clone();
        working["ps"]["state"] = json!("working");
        assert_eq!(d.feed(&list(vec![working]), 3)[0]["ai"]["model"], "claude-sonnet-5-5");
        // None, or not an object: none.
        let mut bad = row("idle", 0);
        bad["ai"] = json!("x");
        d.feed(&list(vec![bad]), 4);
        assert!(d.snap()[0].get("ai").is_none());
    }

    /// A row with no program status is no session, `need` or not: nothing is made up for it, and nothing goes when the need
    /// does.
    #[test]
    fn a_need_alone_is_no_session() {
        let mut d = Diff::default();
        let plain = json!({"id": "t1", "name": "a", "dead": false});
        d.feed(&list(vec![plain.clone()]), 1);
        let mut needs = plain.clone();
        needs["need"] = json!("codex 用不了默认模型");
        assert!(d.feed(&list(vec![needs.clone()]), 2).is_empty());
        assert!(d.snap().is_empty());
        assert!(d.feed(&list(vec![plain.clone()]), 3).is_empty(), "no gone either");
        assert!(d.feed(&list(vec![needs]), 4).is_empty());
        // A status with no state is none either.
        let mut no_state = plain;
        no_state["ps"] = json!({"seq": 1});
        no_state["need"] = json!("x");
        assert!(d.feed(&list(vec![no_state]), 5).is_empty());
        assert!(d.snap().is_empty());
    }

    /// On a session, why its shell waits for the person is news: it comes, changes and goes with an event.
    #[test]
    fn a_need_on_a_session_is_news() {
        let mut d = Diff::default();
        let mut r = row("idle", 0);
        d.feed(&list(vec![r.clone()]), 1);
        r["need"] = json!("x");
        let got = d.feed(&list(vec![r.clone()]), 2);
        assert_eq!((got.len(), &got[0]["need"], &got[0]["state"]), (1, &json!("x"), &json!("idle")), "{got:?}");
        assert!(d.feed(&list(vec![r.clone()]), 3).is_empty(), "the same again: nothing");
        r["need"] = json!("y");
        assert_eq!(d.feed(&list(vec![r.clone()]), 4)[0]["need"], "y");
        r.as_object_mut().unwrap().remove("need");
        let got = d.feed(&list(vec![r]), 5);
        assert!(got.len() == 1 && got[0].get("need").is_none() && got[0]["t"] == "state", "{got:?}");
    }

    #[test]
    fn progress_alone_says_nothing() {
        let mut d = Diff::default();
        d.feed(&list(vec![row("working", 1)]), 1);
        let mut r = row("working", 1);
        r["ps"]["progress"] = json!(40);
        r["ps"]["msg"] = json!("later");
        assert!(d.feed(&list(vec![r]), 2).is_empty());
        assert_eq!(d.snap()[0]["msg"], "later");
    }

    #[test]
    fn a_new_question_while_blocked_is_news() {
        let mut d = Diff::default();
        d.feed(&list(vec![row("blocked", 2)]), 1);
        assert!(d.feed(&list(vec![row("blocked", 2)]), 2).is_empty());
        let ev = d.feed(&list(vec![row("blocked", 3)]), 3);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0]["t"], "state");
        assert_eq!(ev[0]["seq"], 3);
    }

    #[test]
    fn dead_or_statusless_rows_are_gone() {
        let mut d = Diff::default();
        let two = vec![row("idle", 0), json!({"id":"t2","name":"b","dead":false,"ps":{"state":"idle","seq":0,"since":1}})];
        d.feed(&list(two), 1);
        let mut dead = row("idle", 0);
        dead["dead"] = json!(true);
        let nops = json!({"id":"t2","name":"b","dead":false});
        let ev = d.feed(&list(vec![dead, nops]), 2);
        assert_eq!(ev, vec![json!({"t":"gone","session":"t1"}), json!({"t":"gone","session":"t2"})]);
        assert!(d.snap().is_empty());
    }

    #[test]
    fn what_opencode_asks_is_its_message() {
        let msg = |ps: Value| {
            let mut d = Diff::default();
            d.feed(&list(vec![]), 1);
            let mut r = row("blocked", 1);
            r["ps"].as_object_mut().unwrap().extend(ps.as_object().unwrap().clone());
            d.feed(&list(vec![r]), 2)[0].get("msg").cloned()
        };
        let fixed = "Permission needs input";
        assert_eq!(
            msg(json!({"app":"opencode","msg":fixed,"ask":{"kind":"command","text":"git commit\n  -m x","whole":true}})),
            Some(json!("git commit -m x"))
        );
        // Not read: no words rather than words that say nothing.
        assert_eq!(msg(json!({"app":"opencode","msg":fixed})), None);
        assert_eq!(msg(json!({"app":"other","msg":fixed})), Some(json!(fixed)));
        // dsh-tui's own words, in either language: what was read, or nothing.
        for fixed in DSH_FIXED {
            assert_eq!(msg(json!({"app":"dsh","msg":fixed})), None, "{fixed}");
            assert_eq!(msg(json!({"app":"other","msg":fixed})), Some(json!(fixed)));
        }
        assert_eq!(msg(json!({"app":"dsh","msg":"Waiting for your input…","ask":{"kind":"command","text":"echo hi","whole":true}})), Some(json!("echo hi")));
    }

    #[test]
    fn looking_at_always_allow_is_no_news() {
        let ask = |seq: u64, asked: Option<u64>, ask: Value| {
            let mut r = row("blocked", seq);
            r["ps"].as_object_mut().unwrap().extend(json!({"app": "opencode", "asked": asked, "ask": ask}).as_object().unwrap().clone());
            list(vec![r])
        };
        let touch = json!({"kind": "command", "text": "touch a", "whole": true});
        let scope = json!({"kind": "scope", "text": "touch *", "whole": true, "of": "touch\na"});
        let mut d = Diff::default();
        d.feed(&ask(1, None, touch.clone()), 1);
        assert!(d.feed(&ask(2, Some(1), scope.clone()), 2).is_empty());
        assert_eq!((&d.snap()[0]["msg"], &d.snap()[0]["seq"]), (&json!("touch a"), &json!(1)));
        assert!(d.feed(&ask(3, Some(1), touch.clone()), 3).is_empty(), "back");
        assert_eq!(d.feed(&ask(4, None, touch), 4).len(), 1, "asked again");
        // The next question, its scope seen first.
        let ev = d.feed(&ask(6, Some(5), scope), 6);
        assert_eq!((&ev[0]["seq"], &ev[0]["msg"]), (&json!(5), &json!("touch a")));
        // A scope with nothing known of its command.
        let ev = d.feed(&ask(7, None, json!({"kind": "scope", "text": "rm *", "whole": false})), 7);
        assert_eq!(ev[0].get("msg"), None);
    }

    #[test]
    fn msg_is_cut_to_500_chars() {
        let mut d = Diff::default();
        d.feed(&list(vec![]), 1);
        let mut r = row("blocked", 1);
        r["ps"]["msg"] = json!("é".repeat(600));
        let ev = d.feed(&list(vec![r]), 2);
        assert_eq!(ev[0]["msg"].as_str().unwrap().chars().count(), 500);
    }
}
