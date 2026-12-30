//! The round table's TV (rapp-tv spec 2026-12-30): its document `tv` in the center service, and how it is shown. Pure,
//! and here so that every reader and writer runs the same code: on a computer the service (`chat::tv_ipc` reads and
//! writes it, `chat::tv_now` says where a source plays there), on a phone or tablet the hub (`tv_now`, `tv_change` in
//! rust/hub/src/tv.rs, for the round table's `rt` bridge; rt-ios-tv-speak).
//!
//! `{"v":1,"seq":N,"channels":[{"name","src","by","at"}],"now":{"seq","channel","title","src","by","at","until"}|null}`:
//! `now` null is the meeting, and so is a `now` past its `until` (R5.4), which nobody needs to write.

use serde_json::{json, Value};

/// The document's name in the center service.
pub const DOC: &str = "tv";
/// The most channels (R3.7).
pub const MAX_CHANNELS: usize = 32;
/// The longest name of a channel, and title, in characters.
pub const NAME_MAX: usize = 20;
/// How long a picture, and a video file at most, stays on when nobody said (§8).
pub const IMAGE_MS: u64 = 120_000;
pub const VIDEO_MS: u64 = 1_800_000;
/// [`name_ok`] when a 33rd would be added.
pub const TOO_MANY: &str = "too many";

/// `v` as a document: what is not one (none yet, or written wrong by some other version) is the empty one, a channel
/// that is not one is left out. The center service hands a document not there yet as null (V4).
pub fn doc_of(v: Value) -> Value {
    let seq = v["seq"].as_u64().unwrap_or(0);
    let channels: Vec<Value> = v["channels"].as_array().into_iter().flatten().filter(|c| c["name"].is_string() && c["src"].is_object()).cloned().collect();
    let now = if v["now"].is_object() { v["now"].clone() } else { Value::Null };
    json!({"v": 1, "seq": seq, "channels": channels, "now": now})
}

/// What is on (R5.4): `now`, unless it is none or past its `until`. Every reader goes by this.
pub fn current(doc: &Value, now_ms: u64) -> Option<&Value> {
    let n = &doc["now"];
    if !n.is_object() {
        return None;
    }
    match n["until"].as_u64() {
        Some(until) if until <= now_ms => None,
        _ => Some(n),
    }
}

fn channels(doc: &Value) -> &[Value] {
    doc["channels"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn find<'a>(doc: &'a Value, name: &str) -> Option<&'a Value> {
    channels(doc).iter().find(|c| c["name"] == name)
}

/// Whether `name` may name a channel (R3.7): why not, in a few words, or [`TOO_MANY`] when `adding` a 33rd.
pub fn name_ok(name: &str, doc: &Value, adding: bool) -> Result<(), &'static str> {
    let n = name.chars().count();
    if n == 0 {
        return Err("不能是空的");
    }
    if n > NAME_MAX {
        return Err("最多 20 个字");
    }
    if name.chars().any(char::is_control) {
        return Err("不能有换行和控制字符");
    }
    if name.trim() != name {
        return Err("前后不能有空格");
    }
    if name.contains(['/', '\\', ':']) {
        return Err("不能有 / \\ :");
    }
    if name.starts_with(['-', '.', '~']) {
        return Err("不能以 - . ~ 开头");
    }
    if name == "会议" || name.eq_ignore_ascii_case("meeting") {
        return Err("「会议」是电视本来的样子，不能当台名");
    }
    if adding && find(doc, name).is_none() && channels(doc).len() >= MAX_CHANNELS {
        return Err(TOO_MANY);
    }
    Ok(())
}

fn bump(doc: &mut Value) -> u64 {
    let seq = doc["seq"].as_u64().unwrap_or(0) + 1;
    doc["seq"] = json!(seq);
    seq
}

/// `entry` on now: the switch's `seq` is the next one.
pub fn show(mut doc: Value, mut entry: Value) -> Value {
    entry["seq"] = json!(bump(&mut doc));
    doc["now"] = entry;
    doc
}

/// Back to the meeting; with `if_seq` only while what is on is that switch (R3.6). Whether anything changed.
pub fn meeting(mut doc: Value, if_seq: Option<u64>, now_ms: u64) -> (Value, bool) {
    if let Some(want) = if_seq {
        if current(&doc, now_ms).and_then(|n| n["seq"].as_u64()) != Some(want) {
            return (doc, false);
        }
    }
    bump(&mut doc);
    doc["now"] = Value::Null;
    (doc, true)
}

/// `ch` registered; one of the same name has its source changed where it is. Whether it is new.
pub fn add(mut doc: Value, ch: Value) -> (Value, bool) {
    let name = ch["name"].as_str().unwrap_or_default().to_string();
    let list = doc["channels"].as_array_mut().expect("doc_of made it");
    match list.iter_mut().find(|c| c["name"] == name.as_str()) {
        Some(c) => {
            *c = ch;
            (doc, false)
        }
        None => {
            list.push(ch);
            (doc, true)
        }
    }
}

/// Channel `name` taken away, and whether it was on (then the TV goes back to the meeting); none without it.
pub fn rm(mut doc: Value, name: &str, now_ms: u64) -> Option<(Value, bool)> {
    let list = doc["channels"].as_array_mut()?;
    let at = list.iter().position(|c| c["name"] == name)?;
    list.remove(at);
    let on = current(&doc, now_ms).is_some_and(|n| n["channel"] == name);
    if on {
        bump(&mut doc);
        doc["now"] = Value::Null;
    }
    Some((doc, on))
}

/// When a switch at `at` goes back to the meeting by itself (§8): `--stay` never, `--for` then, else by its kind.
pub fn until_of(src: &Value, for_s: Option<u64>, stay: bool, at: u64) -> Option<u64> {
    if stay {
        return None;
    }
    if let Some(s) = for_s {
        return Some(at + s * 1000);
    }
    match src["kind"].as_str() {
        Some("image") => Some(at + IMAGE_MS),
        Some("video") => Some(at + VIDEO_MS),
        _ => None,
    }
}

/// A title as it may be kept: no control characters, at most [`NAME_MAX`] characters.
pub fn title_of(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect()
}

/// `url` (or a path) up to its query or fragment: what may be shown anywhere (R6.6).
pub fn bare(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or_default().to_string()
}

/// `src` with its address cut at the query (R6.6).
pub fn safe_src(src: &Value) -> Value {
    let mut s = src.clone();
    for k in ["url", "path"] {
        if let Some(u) = s[k].as_str().map(bare) {
            s[k] = json!(u);
        }
    }
    s
}

/// How a source plays: a file by its kind, a web address by its `as`; another kind (a window, of phase 2) none.
pub fn as_of(src: &Value) -> Value {
    match src["kind"].as_str() {
        Some("web") => src["as"].clone(),
        Some(k @ ("image" | "video")) => json!(k),
        _ => Value::Null,
    }
}

fn by_of(by: &Value, names: &dyn Fn(&str) -> Option<String>, owner: bool) -> Value {
    let device = by["device"].as_str().unwrap_or_default();
    let mut v = json!({"device": device, "name": names(device).unwrap_or_else(|| device.to_string())});
    if owner {
        v["owner"] = json!(by["owner"] == true);
    }
    v
}

fn on_of(n: &Value, names: &dyn Fn(&str) -> Option<String>) -> Value {
    json!({"seq": n["seq"], "channel": n["channel"], "title": n["title"], "kind": n["src"]["kind"], "as": as_of(&n["src"]),
        "by": by_of(&n["by"], names, true), "at": n["at"], "until": n["until"]})
}

/// `chat ls`'s `tv` (§7.1): no source, no address; `names` gives a device's Host's name.
pub fn view(doc: &Value, now_ms: u64, names: &dyn Fn(&str) -> Option<String>) -> Value {
    let on = current(doc, now_ms).map_or(Value::Null, |n| on_of(n, names));
    let list: Vec<Value> = channels(doc)
        .iter()
        .map(|c| json!({"name": c["name"], "kind": c["src"]["kind"], "as": as_of(&c["src"]), "by": by_of(&c["by"], names, false)}))
        .collect();
    json!({"seq": doc["seq"], "on": on, "channels": list})
}

/// `rapp tv ls --json` (and what the changes answer with): [`view`] with each source cut at its query, and when each
/// channel was registered.
pub fn listing(doc: &Value, now_ms: u64, names: &dyn Fn(&str) -> Option<String>) -> Value {
    let mut v = view(doc, now_ms, names);
    if let Some(n) = current(doc, now_ms) {
        v["on"]["src"] = safe_src(&n["src"]);
    }
    for (row, c) in v["channels"].as_array_mut().into_iter().flatten().zip(channels(doc)) {
        row["src"] = safe_src(&c["src"]);
        row["at"] = c["at"].clone();
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u64 = 1_798_600_000_000;

    fn web(url: &str) -> Value {
        json!({"kind": "web", "as": "page", "url": url})
    }

    fn ch(name: &str, src: Value) -> Value {
        json!({"name": name, "src": src, "by": {"device": "462920235", "term": null, "owner": false}, "at": AT})
    }

    fn entry(channel: Option<&str>, src: Value, until: Option<u64>) -> Value {
        json!({"channel": channel, "title": channel.unwrap_or("x"), "src": src, "by": {"device": "462920235", "term": null, "owner": false}, "at": AT, "until": until})
    }

    fn names(d: &str) -> Option<String> {
        (d == "462920235").then(|| "小庇".to_string())
    }

    #[test]
    fn a_missing_document_is_the_empty_one() {
        assert_eq!(doc_of(Value::Null), json!({"v": 1, "seq": 0, "channels": [], "now": null}));
    }

    #[test]
    fn a_broken_document_reads_as_empty() {
        assert_eq!(doc_of(json!("x")), doc_of(Value::Null));
        assert_eq!(doc_of(json!([1, 2])), doc_of(Value::Null));
        let d = doc_of(json!({"v": 1, "seq": "7", "channels": {"a": 1}, "now": 3}));
        assert_eq!(d, doc_of(Value::Null), "{d}");
        // What is not a channel goes; the rest stays as it was.
        let d = doc_of(json!({"v": 1, "seq": 4, "channels": [ch("a", web("https://a")), 5, {"name": 3}], "now": null}));
        assert_eq!(d["channels"].as_array().unwrap().len(), 1);
        assert_eq!(d["seq"], 4);
    }

    #[test]
    fn show_bumps_seq_and_sets_now() {
        let d = show(doc_of(Value::Null), entry(Some("鱼缸"), web("https://a"), None));
        assert_eq!((&d["seq"], &d["now"]["seq"], &d["now"]["channel"]), (&json!(1), &json!(1), &json!("鱼缸")));
        let d = show(d, entry(None, web("https://b"), None));
        assert_eq!((&d["seq"], &d["now"]["seq"], &d["now"]["channel"]), (&json!(2), &json!(2), &Value::Null));
        assert_eq!(current(&d, AT).unwrap()["src"]["url"], "https://b");
    }

    #[test]
    fn meeting_clears_now() {
        let d = show(doc_of(Value::Null), entry(None, web("https://a"), None));
        let (d, changed) = meeting(d, None, AT);
        assert!(changed);
        assert_eq!((&d["seq"], &d["now"]), (&json!(2), &Value::Null));
        assert!(current(&d, AT).is_none());
    }

    #[test]
    fn meeting_if_seq_only_when_it_matches() {
        let d = show(show(doc_of(Value::Null), entry(None, web("https://a"), None)), entry(None, web("https://b"), None));
        let (same, changed) = meeting(d.clone(), Some(1), AT);
        assert!(!changed);
        assert_eq!(same, d, "a later one is not switched off");
        let (off, changed) = meeting(d.clone(), Some(2), AT);
        assert!(changed);
        assert_eq!(off["now"], Value::Null);
        let (again, changed) = meeting(off.clone(), Some(3), AT);
        assert!(!changed, "already the meeting");
        assert_eq!(again, off);
        // Past its time it is the meeting already: nothing to switch off.
        let d = show(doc_of(Value::Null), entry(None, web("https://a"), Some(AT)));
        assert_eq!(meeting(d.clone(), Some(1), AT + 1), (d, false));
    }

    #[test]
    fn rm_the_one_on_goes_back_to_meeting() {
        let (d, new) = add(doc_of(Value::Null), ch("鱼缸", web("https://a")));
        assert!(new);
        let (d, _) = add(d, ch("门口", web("https://b")));
        let d = show(d, entry(Some("鱼缸"), web("https://a"), None));
        let (d2, was_on) = rm(d.clone(), "门口", AT).unwrap();
        assert!(!was_on);
        assert_eq!((&d2["seq"], &d2["now"]["channel"]), (&json!(1), &json!("鱼缸")));
        let (d3, was_on) = rm(d2, "鱼缸", AT).unwrap();
        assert!(was_on);
        assert_eq!((&d3["seq"], &d3["now"], d3["channels"].as_array().unwrap().len()), (&json!(2), &Value::Null, 0));
        assert!(rm(d3, "鱼缸", AT).is_none());
    }

    #[test]
    fn add_with_the_same_name_changes_it_in_place() {
        let (d, _) = add(doc_of(Value::Null), ch("a", web("https://a")));
        let (d, _) = add(d, ch("b", web("https://b")));
        let (d, new) = add(d, ch("a", web("https://c")));
        assert!(!new);
        let names: Vec<&str> = d["channels"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(d["channels"][0]["src"]["url"], "https://c");
        assert_eq!(d["seq"], 0, "adding switches nothing");
    }

    #[test]
    fn past_until_is_meeting_and_the_document_is_left() {
        let d = show(doc_of(Value::Null), entry(None, web("https://a"), Some(AT + 5)));
        assert!(current(&d, AT + 4).is_some());
        assert!(current(&d, AT + 5).is_none());
        let before = d.clone();
        assert_eq!(view(&d, AT + 6, &names)["on"], Value::Null);
        assert_eq!(listing(&d, AT + 6, &names)["on"], Value::Null);
        assert_eq!(d, before);
    }

    #[test]
    fn default_lengths() {
        let img = json!({"kind": "image", "addr": "rapp://1/t/a.png", "name": "a.png", "size": 1});
        let vid = json!({"kind": "video", "addr": "rapp://1/t/a.mp4", "name": "a.mp4", "size": 1});
        assert_eq!(until_of(&img, None, false, AT), Some(AT + 120_000));
        assert_eq!(until_of(&vid, None, false, AT), Some(AT + 1_800_000));
        assert_eq!(until_of(&web("https://a"), None, false, AT), None);
        for src in [&img, &vid, &web("https://a")] {
            assert_eq!(until_of(src, Some(30), false, AT), Some(AT + 30_000));
            assert_eq!(until_of(src, None, true, AT), None);
        }
    }

    #[test]
    fn name_rules() {
        let d = doc_of(Value::Null);
        assert_eq!(name_ok("鱼缸", &d, true), Ok(()));
        assert_eq!(name_ok(&"字".repeat(20), &d, true), Ok(()));
        for bad in ["", "a/b", "a\\b", "a:b", "-a", ".a", "~a", "会议", "meeting", "Meeting", " a"] {
            assert!(name_ok(bad, &d, true).is_err(), "{bad:?}");
        }
        assert!(name_ok(&"字".repeat(21), &d, true).is_err());
        let mut d = d;
        for i in 0..32 {
            d = add(d, ch(&format!("t{i}"), web("https://a"))).0;
        }
        assert_eq!(name_ok("t32", &d, true), Err(TOO_MANY));
        assert_eq!(name_ok("t5", &d, true), Ok(()), "the same name changes it");
        assert_eq!(name_ok("t32", &d, false), Ok(()), "not adding: no count");
    }

    #[test]
    fn a_name_with_a_control_char_is_refused() {
        for bad in ["a\nb", "a\u{1b}[2J", "a\tb"] {
            assert!(name_ok(bad, &doc_of(Value::Null), true).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn bare_drops_query_and_fragment() {
        assert_eq!(bare("https://a.b/c?k=1#x"), "https://a.b/c");
        assert_eq!(bare("https://a.b/c#x?k"), "https://a.b/c");
        assert_eq!(bare("/cam/index.m3u8?k=s3cret"), "/cam/index.m3u8");
        assert_eq!(bare("https://a.b/c"), "https://a.b/c");
    }

    #[test]
    fn views_carry_no_query() {
        let port = json!({"kind": "web", "as": "video", "device": "462920235", "port": 8080, "proto": "http", "path": "/cam/i.m3u8?k=s3cret"});
        let (d, _) = add(doc_of(Value::Null), ch("鱼缸", port.clone()));
        let d = show(d, entry(Some("鱼缸"), port, None));
        let (d, _) = add(d, ch("页", web("https://a.b/live?token=s3cret#f")));
        for v in [view(&d, AT, &names), listing(&d, AT, &names)] {
            let text = v.to_string();
            assert!(!text.contains("s3cret") && !text.contains('?'), "{text}");
        }
        assert_eq!(listing(&d, AT, &names)["on"]["src"]["path"], "/cam/i.m3u8");
        assert_eq!(listing(&d, AT, &names)["channels"][1]["src"]["url"], "https://a.b/live");
    }

    #[test]
    fn view_shape() {
        let d = doc_of(Value::Null);
        assert_eq!(view(&d, AT, &names), json!({"seq": 0, "on": null, "channels": []}));
        let (d, _) = add(d, ch("鱼缸", web("https://a")));
        let d = show(d, entry(Some("鱼缸"), web("https://a"), None));
        assert_eq!(
            view(&d, AT, &names),
            json!({
                "seq": 1,
                "on": {"seq": 1, "channel": "鱼缸", "title": "鱼缸", "kind": "web", "as": "page",
                       "by": {"device": "462920235", "name": "小庇", "owner": false}, "at": AT, "until": null},
                "channels": [{"name": "鱼缸", "kind": "web", "as": "page", "by": {"device": "462920235", "name": "小庇"}}]
            })
        );
        let img = json!({"kind": "image", "addr": "rapp://9/t/a.png", "name": "a.png", "size": 1});
        let mut e = entry(None, img, Some(AT + 120_000));
        e["by"] = json!({"device": "999", "term": "term:pty:x", "owner": true});
        let v = view(&show(d, e), AT, &names);
        assert_eq!((&v["on"]["kind"], &v["on"]["as"], &v["on"]["channel"]), (&json!("image"), &json!("image"), &Value::Null));
        assert_eq!(v["on"]["by"], json!({"device": "999", "name": "999", "owner": true}), "a device not known: its id");
    }

    #[test]
    fn an_unknown_kind_is_listed() {
        let win = json!({"kind": "window", "id": 7});
        let (d, _) = add(doc_of(Value::Null), ch("窗口", win.clone()));
        let d = show(d, entry(Some("窗口"), win, None));
        let v = listing(&d, AT, &names);
        assert_eq!((&v["channels"][0]["kind"], &v["channels"][0]["as"]), (&json!("window"), &Value::Null));
        assert_eq!(v["on"]["kind"], "window");
    }
}
