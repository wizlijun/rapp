//! The round table's TV on a phone or tablet (rt-ios-tv-speak; rapp-tv spec §5, §7.2): the app reads and writes the
//! center service's `tv` document itself (`/prefs/v1/tv`), as it does `context` for 项目经理 (`ctx_pm`); what it says
//! and how it changes are `rapp_net::tv`'s, the same code `rapp tv` runs in the service. Nothing here asks a device or
//! the network, nor writes a log line: a source's address may carry a token (A4).
//!
//! `{"cmd":"tv_now","data","names":{"<device>":"<name>"}}` answers `{"event":"tv_now","answer","src"}`: `answer` is
//! `rapp tv now --json`'s (§7.2) without `play` and `why` (where a source plays is the app's to say: a phone reaches
//! another device's port and files its own way), `src` the source on now as the document has it (null: the meeting).
//! `{"cmd":"tv_change","data","action":"show","name","device"}` switches to the channel `name`, by the owner on this
//! phone (`device`: its id, or none): `{"event":"tv_change","data","changed":true,"seq","tv"}`, or
//! `{"event":"tv_change","refused":"no channel"}`. `{"cmd":"tv_change","data","action":"meeting","if_seq"?}` goes back
//! to the meeting (R3.6): `{"event":"tv_change","data","changed","tv"}`. `data` is the document to write back (only when
//! `changed`); `tv` is `rapp tv ls --json`'s listing of it, no query in any address (R6.6).

use anyhow::{bail, Context, Result};
use rapp_net::tv;
use serde_json::{json, Value};

pub(crate) fn command(cmd: &str, v: &Value) -> Result<Value> {
    command_at(cmd, v, rapp_net::audit::now_ms())
}

/// [`command`] at `now_ms`.
pub(crate) fn command_at(cmd: &str, v: &Value, now_ms: u64) -> Result<Value> {
    let doc = tv::doc_of(v.get("data").cloned().unwrap_or(Value::Null));
    let names = v.get("names").cloned().unwrap_or(Value::Null);
    let name_of = |d: &str| names[d].as_str().filter(|n| !n.is_empty()).map(String::from);
    match cmd {
        "tv_now" => {
            let seq = doc["seq"].clone();
            Ok(match tv::current(&doc, now_ms) {
                None => json!({"event": cmd, "src": null, "answer": {"ok": true, "seq": seq, "on": false, "channel": null, "title": null,
                    "kind": null, "by": null, "at": null, "until": null, "play": null, "why": null}}),
                Some(n) => {
                    let device = n["by"]["device"].as_str().unwrap_or_default();
                    let by = json!({"device": device, "name": name_of(device).unwrap_or_else(|| device.to_string()), "owner": n["by"]["owner"] == true});
                    json!({"event": cmd, "src": n["src"], "answer": {"ok": true, "seq": seq, "on": true, "channel": n["channel"],
                        "title": n["title"], "kind": n["src"]["kind"], "by": by, "at": n["at"], "until": n["until"], "play": null, "why": null}})
                }
            })
        }
        "tv_change" => {
            let (next, mut extra) = match v.get("action").and_then(Value::as_str) {
                Some("show") => {
                    let name = v.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).context("missing name")?;
                    let Some(ch) = doc["channels"].as_array().into_iter().flatten().find(|c| c["name"] == name) else {
                        return Ok(json!({"event": cmd, "refused": "no channel"}));
                    };
                    let src = ch["src"].clone();
                    let device = v.get("device").and_then(Value::as_str).unwrap_or_default();
                    // The phone's own app is the owner's (as its `say`): no terminal, the owner's switch (R6.4).
                    let by = json!({"device": device, "term": null, "owner": true});
                    let until = tv::until_of(&src, None, false, now_ms);
                    let entry = json!({"channel": name, "title": tv::title_of(name), "src": src, "by": by, "at": now_ms, "until": until});
                    let next = tv::show(doc.clone(), entry);
                    let seq = next["now"]["seq"].clone();
                    (Some(next), json!({"changed": true, "seq": seq}))
                }
                Some("meeting") => {
                    let if_seq = match v.get("if_seq") {
                        None | Some(Value::Null) => None,
                        Some(n) => Some(n.as_u64().context("bad if_seq")?),
                    };
                    let (next, changed) = tv::meeting(doc.clone(), if_seq, now_ms);
                    (changed.then_some(next), json!({"changed": changed}))
                }
                _ => bail!("bad action"),
            };
            let shown = next.as_ref().unwrap_or(&doc);
            extra["tv"] = tv::listing(shown, now_ms, &name_of);
            extra["event"] = json!(cmd);
            extra["data"] = next.unwrap_or(Value::Null);
            Ok(extra)
        }
        _ => bail!("unknown command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u64 = 1_798_600_000_000;

    fn doc() -> Value {
        json!({"v": 1, "seq": 3, "channels": [
            {"name": "鱼缸", "src": {"kind": "web", "as": "video", "device": "462920235", "port": 8080, "proto": "http", "path": "/cam/i.m3u8?k=s3cret"},
             "by": {"device": "462920235", "term": null, "owner": false}, "at": AT},
            {"name": "截图", "src": {"kind": "image", "addr": "rapp://462920235/term:pty:1/a.png", "name": "a.png", "size": 9},
             "by": {"device": "462920235", "term": null, "owner": false}, "at": AT}
        ], "now": null})
    }

    fn names() -> Value {
        json!({"462920235": "小庇"})
    }

    #[test]
    fn now_is_the_meeting_or_what_is_on_with_its_source() {
        let m = command_at("tv_now", &json!({"data": doc(), "names": names()}), AT).unwrap();
        assert_eq!(m["src"], Value::Null);
        assert_eq!(m["answer"], json!({"ok": true, "seq": 3, "on": false, "channel": null, "title": null, "kind": null, "by": null,
            "at": null, "until": null, "play": null, "why": null}));
        // No document yet: the empty one, seq 0.
        assert_eq!(command_at("tv_now", &json!({}), AT).unwrap()["answer"]["seq"], 0);
        let on = command_at("tv_change", &json!({"data": doc(), "action": "show", "name": "鱼缸", "device": "537063009"}), AT).unwrap();
        let m = command_at("tv_now", &json!({"data": on["data"], "names": names()}), AT + 1).unwrap();
        assert_eq!(m["src"]["path"], "/cam/i.m3u8?k=s3cret", "the app plays it: the query is kept for it");
        assert_eq!(m["answer"]["on"], true);
        assert_eq!((&m["answer"]["seq"], &m["answer"]["channel"], &m["answer"]["kind"]), (&json!(4), &json!("鱼缸"), &json!("web")));
        assert_eq!(m["answer"]["by"], json!({"device": "537063009", "name": "537063009", "owner": true}));
        assert_eq!((&m["answer"]["play"], &m["answer"]["why"]), (&Value::Null, &Value::Null));
        // As `rapp tv now`: the same keys.
        let keys: Vec<&String> = m["answer"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["at", "by", "channel", "kind", "ok", "on", "play", "seq", "title", "until", "why"]);
    }

    #[test]
    fn show_is_the_owners_switch_to_a_channel() {
        let r = command_at("tv_change", &json!({"data": doc(), "action": "show", "name": "截图", "device": "537063009", "names": names()}), AT).unwrap();
        assert_eq!((&r["event"], &r["changed"], &r["seq"]), (&json!("tv_change"), &json!(true), &json!(4)));
        let now = &r["data"]["now"];
        assert_eq!(now["by"], json!({"device": "537063009", "term": null, "owner": true}));
        assert_eq!((&now["channel"], &now["title"], &now["at"]), (&json!("截图"), &json!("截图"), &json!(AT)));
        assert_eq!(now["until"], json!(AT + tv::IMAGE_MS), "a picture goes back to the meeting by itself, as rapp tv show");
        assert_eq!(r["data"]["channels"], doc()["channels"], "the channels stay as they were");
        assert_eq!(r["tv"]["on"]["by"]["owner"], true);
        let web = command_at("tv_change", &json!({"data": doc(), "action": "show", "name": "鱼缸"}), AT).unwrap();
        assert_eq!(web["data"]["now"]["until"], Value::Null, "a web address stays on");
        assert_eq!(web["data"]["now"]["by"]["device"], "");
        let text = web["tv"].to_string();
        assert!(!text.contains("s3cret") && !text.contains('?'), "{text}");
    }

    #[test]
    fn show_refuses_a_channel_that_is_not_there() {
        let r = command_at("tv_change", &json!({"data": doc(), "action": "show", "name": "门口"}), AT).unwrap();
        assert_eq!(r, json!({"event": "tv_change", "refused": "no channel"}));
        assert!(command_at("tv_change", &json!({"data": doc(), "action": "show"}), AT).is_err());
        assert!(command_at("tv_change", &json!({"data": doc(), "action": "louder"}), AT).is_err());
        assert!(command_at("tv_zap", &json!({}), AT).is_err());
    }

    #[test]
    fn meeting_only_when_it_is_still_that_switch() {
        let on = command_at("tv_change", &json!({"data": doc(), "action": "show", "name": "鱼缸"}), AT).unwrap()["data"].clone();
        let later = command_at("tv_change", &json!({"data": on, "action": "meeting", "if_seq": 3}), AT).unwrap();
        assert_eq!((&later["changed"], &later["data"]), (&json!(false), &Value::Null), "nothing to write");
        assert_eq!(later["tv"]["on"]["channel"], "鱼缸");
        let off = command_at("tv_change", &json!({"data": on, "action": "meeting", "if_seq": 4}), AT).unwrap();
        assert_eq!((&off["changed"], &off["data"]["now"], &off["data"]["seq"]), (&json!(true), &Value::Null, &json!(5)));
        let plain = command_at("tv_change", &json!({"data": on, "action": "meeting", "if_seq": null}), AT).unwrap();
        assert_eq!(plain["changed"], true);
        assert!(command_at("tv_change", &json!({"data": on, "action": "meeting", "if_seq": "4"}), AT).is_err());
        // A picture past its time is the meeting already.
        let pic = command_at("tv_change", &json!({"data": doc(), "action": "show", "name": "截图"}), AT).unwrap()["data"].clone();
        let gone = command_at("tv_change", &json!({"data": pic, "action": "meeting", "if_seq": 4}), AT + tv::IMAGE_MS).unwrap();
        assert_eq!(gone["changed"], false);
        assert_eq!(command_at("tv_now", &json!({"data": pic}), AT + tv::IMAGE_MS).unwrap()["answer"]["on"], false);
    }
}
