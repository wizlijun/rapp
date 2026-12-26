use super::*;
use crate::center_doc::{get_with, open};
use crate::outbox::{Dial, DialErr};
use std::net::SocketAddr;
use tokio::net::{TcpListener, TcpStream};

fn bar(name: &str, value: f64, level: &str, at: u64) -> Value {
    let abbr = if name == "load" { "LD" } else { "TK" };
    json!({"who": "x", "name": name, "abbr": abbr, "value": value, "level": level, "at": at, "ttl": 300, "from": "builtin"})
}

fn two(ld: f64, tk: f64, level: &str) -> Vec<Value> {
    vec![bar("load", ld, "ok", 1000), bar("quota", tk, level, 1000)]
}

#[test]
fn waits_are_a_minute_give_or_take_fifteen_seconds_at_random() {
    assert_eq!(wait_for(0.0), Duration::from_secs(45));
    assert_eq!(wait_for(0.5), Duration::from_secs(60));
    assert_eq!(wait_for(1.0), Duration::from_secs(75));
    assert_eq!(wait_for(f64::NAN), Duration::from_secs(60));
    let waits: Vec<Duration> = (0..300).map(|_| next_wait()).collect();
    assert!(waits.iter().all(|w| (Duration::from_secs(45)..=Duration::from_secs(75)).contains(w)), "{waits:?}");
    let mut ms: Vec<u128> = waits.iter().map(Duration::as_millis).collect();
    ms.sort_unstable();
    ms.dedup();
    assert!(ms.len() > 100, "not all at once: {} different waits", ms.len());
}

#[test]
fn a_write_replaces_only_its_own_device() {
    let now = 10 * KEEP;
    let a = snapshot("mini", Some("claude"), &two(70.0, 40.0, "ok"), FAST_TTL, now - 30);
    let b = snapshot("gpu", Some("agy"), &two(20.0, 90.0, "ok"), FAST_TTL, now - 10);
    let doc = merge(merge(Value::Null, "a", &a, now - 30), "b", &b, now - 10);
    let a2 = snapshot("mini", Some("claude"), &two(71.0, 39.0, "ok"), FAST_TTL, now);
    let doc = merge(doc, "a", &a2, now);
    assert_eq!(doc["by"]["a"], a2);
    assert_eq!(doc["by"]["b"], b, "the other device's entry stays");
    assert_eq!(doc["v"], 1);
    // A device not heard from for a week goes; keys of a later version stay; a broken document starts empty.
    let old = snapshot("old", None, &two(1.0, 1.0, "ok"), FAST_TTL, now - KEEP - 1);
    let doc = merge(json!({"v": 1, "x": 1, "by": {"old": old, "bad": {"at": "x"}, "b": b}}), "a", &a2, now);
    assert_eq!(doc["by"].as_object().unwrap().keys().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(doc["x"], 1);
    for bad in [Value::Null, json!([1]), json!({"by": 3})] {
        assert_eq!(merge(bad, "a", &a2, now), json!({"v": 1, "by": {"a": a2}}));
    }
    assert_eq!(snapshot("mini", None, &[], SLOW_TTL, 5), json!({"name": "mini", "at": 5, "ttl": SLOW_TTL, "metrics": []}));
}

#[test]
fn past_its_ttl_a_device_is_grey() {
    let doc = merge(Value::Null, "a", &snapshot("mini", None, &two(70.0, 40.0, "ok"), FAST_TTL, 1000), 1000);
    let l = listed(&doc, 1000 + FAST_TTL);
    assert_eq!((l[0].0.as_str(), l[0].1.as_str(), l[0].2.len()), ("a", "mini", 2));
    assert!(l[0].2.iter().all(|m| m["who"] == "a" && m.get("stale").is_none()), "{l:?}");
    let l = listed(&doc, 1000 + FAST_TTL + 1);
    assert!(l[0].2.iter().all(|m| m["stale"] == true), "the device stopped writing: {l:?}");
    // Written while nobody looked: counts for 20 minutes.
    let doc = merge(Value::Null, "a", &snapshot("mini", None, &[bar("quota", 40.0, "ok", 1000)], SLOW_TTL, 1000), 1000);
    assert!(listed(&doc, 1000 + 290)[0].2[0].get("stale").is_none());
    // A bar past its own ttl is grey though the device just wrote.
    assert_eq!(listed(&doc, 1000 + 301)[0].2[0]["stale"], true);
    assert!(listed(&Value::Null, 1).is_empty());
}

#[test]
fn the_board_has_every_device_this_one_first() {
    let mut doc = Value::Null;
    for (i, id) in ["d1", "d2", "d3", "d4", "d5", "d6", "d7"].iter().enumerate() {
        doc = merge(doc, id, &snapshot(&format!("n{i}"), None, &two(50.0, 50.0, "ok"), FAST_TTL, 1000), 1000);
    }
    let local = ("d3".to_string(), "n2".to_string(), two(99.0, 98.0, "ok"));
    let b = board(Some(local.clone()), listed(&doc, 1010));
    assert_eq!(b.len(), 7);
    assert_eq!(b[0], local, "its own as just worked out, the newest");
    assert_eq!(b.iter().filter(|e| e.0 == "d3").count(), 1);
    assert_eq!(b.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["d3", "d1", "d2", "d4", "d5", "d6", "d7"]);
    assert_eq!(board(None, vec![]), vec![]);
}

#[test]
fn nobody_looking_only_a_change_or_the_heartbeat_is_written() {
    let off = Watch::default();
    let last = Sent { at: 1000, metrics: two(60.0, 50.0, "ok") };
    assert_eq!(due(None, &two(60.0, 50.0, "ok"), off, 1000), Some("first"));
    // A tick a minute on, then another: nothing moved enough, nothing written.
    for t in [1060, 1120, 1000 + HEARTBEAT - 1] {
        assert_eq!(due(Some(&last), &two(60.0, 50.0, "ok"), off, t), None, "{t}");
        assert_eq!(due(Some(&last), &two(74.0, 36.0, "ok"), off, t), None, "less than 15 is not a change");
    }
    assert_eq!(due(Some(&last), &two(75.0, 50.0, "ok"), off, 1060), Some("changed"));
    assert_eq!(due(Some(&last), &two(60.0, 35.0, "ok"), off, 1060), Some("changed"));
    assert_eq!(due(Some(&last), &two(60.0, 49.0, "warn"), off, 1060), Some("changed"), "a level");
    assert_eq!(due(Some(&last), &[bar("load", 60.0, "ok", 1000)], off, 1060), Some("changed"), "a bar gone");
    assert_eq!(due(Some(&last), &two(60.0, 50.0, "ok"), off, 1000 + HEARTBEAT), Some("heartbeat"));
    assert_eq!(due(Some(&last), &[], off, 1000 + HEARTBEAT), None, "no bar: nothing");
    assert_eq!(ttl_for(off), SLOW_TTL);
}

#[test]
fn somebody_looking_every_tick_is_written() {
    let on = Watch { on: true, asked: 0 };
    let last = Sent { at: 1000, metrics: two(60.0, 50.0, "ok") };
    assert_eq!(due(Some(&last), &two(60.0, 50.0, "ok"), on, 1060), Some("watched"), "unchanged too: the heartbeat");
    assert_eq!(ttl_for(on), FAST_TTL);
}

#[test]
fn opening_the_board_asks_everyone_at_once() {
    let mut l = Local::default();
    assert_eq!(signal_due(&mut l, 1000), Some(true), "opened: ask");
    assert_eq!((l.watch_wrote, l.watch_until), (Some(1000), 1000 + WATCH_FOR));
    assert_eq!(signal_due(&mut l, 1005), None, "a chat list asks every 5 s: written once a minute");
    assert_eq!(signal_due(&mut l, 1000 + RENEW), Some(false), "still open: renewed, nobody asked again");
    assert_eq!(signal_due(&mut l, 1000 + RENEW + WATCH_FOR + 1), Some(true), "lapsed, opened again: ask");
    // The signal as the document has it, and what a device makes of it.
    let doc = merge_watch(Value::Null, "a", 1000 + WATCH_FOR, true, 1000);
    assert_eq!(doc, json!({"v": 1, "by": {"a": {"until": 1000 + WATCH_FOR, "asked": 1000}}}));
    let doc = merge_watch(doc, "a", 1060 + WATCH_FOR, false, 1060);
    assert_eq!(doc["by"]["a"], json!({"until": 1060 + WATCH_FOR, "asked": 1000}), "a renewal keeps the ask");
    let doc = merge_watch(doc, "b", 1070 + WATCH_FOR, false, 1070);
    assert_eq!(watch_of(&doc, 1070), Watch { on: true, asked: 1000 });
    // A device that last wrote before the ask writes at once, watched or not.
    let last = Sent { at: 990, metrics: two(60.0, 50.0, "ok") };
    assert_eq!(due(Some(&last), &two(60.0, 50.0, "ok"), Watch { on: false, asked: 1000 }, 1010), Some("asked"));
    let after = Sent { at: 1010, ..last };
    assert_eq!(due(Some(&after), &two(60.0, 50.0, "ok"), Watch { on: false, asked: 1000 }, 1070), None, "asked once, written once");
}

#[test]
fn when_the_signal_lapses_it_goes_back_to_slow() {
    let doc = merge_watch(Value::Null, "a", 1000 + WATCH_FOR, true, 1000);
    assert!(watch_of(&doc, 1000 + WATCH_FOR - 1).on);
    let w = watch_of(&doc, 1000 + WATCH_FOR);
    assert!(!w.on, "the board closed: nobody renews it");
    assert_eq!(ttl_for(w), SLOW_TTL);
    let last = Sent { at: 1100, metrics: two(60.0, 50.0, "ok") };
    assert_eq!(due(Some(&last), &two(60.0, 50.0, "ok"), w, 1180), None);
    // A week on, the entry goes when the document is written.
    let doc = merge_watch(doc, "b", 2000, false, 1000 + WATCH_FOR + KEEP + 1);
    assert_eq!(doc["by"].as_object().unwrap().keys().collect::<Vec<_>>(), ["b"]);
    assert_eq!(watch_of(&Value::Null, 1), Watch::default());
}

struct To(SocketAddr);

impl Dial for To {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        TcpStream::connect(self.0).await.map(|t| Box::new(t) as rapp_conn::Pipe).map_err(|_| DialErr::Down("refused"))
    }
}

#[tokio::test]
async fn devices_writing_at_once_all_land_on_a_real_center() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let server = tokio::spawn(rapp_center::serve_with_log(rapp_center::Config::default(), l, rapp_center::Log::new(|_| {})));
    let ids = ["d1", "d2", "d3", "d4", "d5", "d6", "d7"];
    let writers: Vec<_> = ids
        .iter()
        .map(|id| {
            let id = id.to_string();
            tokio::spawn(async move {
                let mut c = open(&To(addr)).await.unwrap();
                for n in 0..5u64 {
                    let s = snapshot(&id, None, &two(n as f64, 50.0, "ok"), FAST_TTL, 1000 + n);
                    put_with(&mut c, &id, &s, 1000 + n).await.unwrap();
                }
            })
        })
        .collect();
    for w in writers {
        w.await.unwrap();
    }
    let mut c = open(&To(addr)).await.unwrap();
    let (_, doc) = get_with(&mut c, DOC).await.unwrap();
    let got = listed(&doc, 1010);
    assert_eq!(got.len(), 7, "{doc}");
    assert!(got.iter().all(|(_, _, ms)| ms[0]["value"] == json!(4.0)), "each device's last write: {doc}");
    // The signal, written by the device a phone asks, read by another.
    signal_with(&mut c, "d1", true, 2000).await.unwrap();
    let (_, w) = get_with(&mut c, WATCH_DOC).await.unwrap();
    assert_eq!(watch_of(&w, 2001), Watch { on: true, asked: 2000 });
    assert!(!watch_of(&w, 2000 + WATCH_FOR).on);
    server.abort();
}
