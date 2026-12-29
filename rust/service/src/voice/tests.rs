//! `rapp voice` through the IPC, with this test as the app: what it is sent comes out of its connection, and what it says
//! back is a fake recogniser's.

use super::*;
use crate::term_cmd::tests::{dev, Dev};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

const SOON: Duration = Duration::from_secs(10);

/// A connection to the IPC of `d`, with the owner's token or not.
struct Conn(BufReader<TcpStream>);

impl Conn {
    async fn open(d: &Dev, owner: bool) -> Conn {
        let local = d.dir.path().join("local");
        let token = std::fs::read_to_string(local.join("ipc.token")).unwrap();
        let mut first = json!({"token": token});
        if owner {
            first["owner"] = json!(std::fs::read_to_string(local.join(crate::OWNER_TOKEN)).unwrap());
        }
        let mut s = TcpStream::connect(("127.0.0.1", d.svc.ipc_port)).await.unwrap();
        s.write_all(format!("{first}\n").as_bytes()).await.unwrap();
        Conn(BufReader::new(s))
    }

    async fn send(&mut self, v: Value) {
        self.0.get_mut().write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }

    async fn next(&mut self) -> Value {
        let mut line = String::new();
        let n = tokio::time::timeout(SOON, self.0.read_line(&mut line)).await.expect("a line in time").unwrap();
        assert!(n > 0, "the connection ended");
        serde_json::from_str(&line).unwrap()
    }

    /// The connection ends without another line.
    async fn ends(&mut self) {
        let mut line = String::new();
        let n = tokio::time::timeout(SOON, self.0.read_line(&mut line)).await.expect("ends in time").unwrap();
        assert_eq!(n, 0, "{line}");
    }

    /// One command, one answer.
    async fn ask(d: &Dev, owner: bool, cmd: Value) -> Value {
        let mut c = Conn::open(d, owner).await;
        c.send(cmd).await;
        c.next().await
    }
}

/// The app, connected and recording from now on.
async fn app(d: &Dev) -> Conn {
    let mut a = Conn::open(d, true).await;
    a.send(json!({"cmd": "voice_serve"})).await;
    assert_eq!(a.next().await, json!({"ok": true}));
    a
}

/// A `voice_start` the app has taken: its connection, the op the app got, and the recording's number.
async fn started(d: &Dev, a: &mut Conn, max_s: Option<u64>) -> (Conn, String) {
    let mut s = Conn::open(d, true).await;
    s.send(json!({"cmd": "voice_start", "max_s": max_s})).await;
    let op = a.next().await;
    assert_eq!(op["op"], "start", "{op}");
    let id = op["id"].as_str().unwrap().to_string();
    assert!(id_of(&json!({"id": id})).is_some(), "{id}");
    assert_eq!(op["max_ms"], max_s.unwrap_or(MAX_DEFAULT_S) * 1000);
    a.send(json!({"id": id, "ev": "started", "engine": "fake"})).await;
    assert_eq!(s.next().await, json!({"ok": true, "id": id, "started": true, "engine": "fake"}));
    (s, id)
}

fn voice_lines(d: &Dev) -> Vec<Value> {
    d.service_log().lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["ev"] == "voice").collect()
}

/// A recording from start to stop: the words stream to the asker as they come, the stop gets the last of them, and the log
/// has each step by the number, never the words.
#[tokio::test]
async fn words_stream_until_the_stop_which_gets_the_last() {
    let d = dev(|_| None).await;
    let mut a = app(&d).await;
    let (mut s, id) = started(&d, &mut a, None).await;
    a.send(json!({"id": id, "ev": "partial", "text": "zq今天"})).await;
    // The same words again are not a new line.
    a.send(json!({"id": id, "ev": "partial", "text": "zq今天"})).await;
    a.send(json!({"id": id, "ev": "partial", "text": "zq今天天气"})).await;
    // Another recording's line is not this one's.
    a.send(json!({"id": "v00000000", "ev": "partial", "text": "别的"})).await;
    assert_eq!(s.next().await, json!({"id": id, "partial": "zq今天"}));
    assert_eq!(s.next().await, json!({"id": id, "partial": "zq今天天气"}));
    let (d2, id2) = (&d, id.clone());
    let stop = tokio::spawn({
        let mut c = Conn::open(d2, true).await;
        async move {
            c.send(json!({"cmd": "voice_stop", "id": id2})).await;
            c.next().await
        }
    });
    assert_eq!(a.next().await, json!({"op": "stop", "id": id}));
    a.send(json!({"id": id, "ev": "final", "text": "zq今天天气不错"})).await;
    let last = json!({"ok": true, "id": id, "final": "zq今天天气不错", "why": "stop"});
    assert_eq!(stop.await.unwrap(), last);
    assert_eq!(s.next().await, last);
    s.ends().await;
    // Taken: nothing is held for another stop.
    assert_eq!(Conn::ask(&d, true, json!({"cmd": "voice_stop"})).await, json!({"ok": false, "error": "idle"}));
    let log = d.service_log();
    assert!(!log.contains("zq"), "{log}");
    let steps: Vec<_> = voice_lines(&d).iter().filter(|l| l["trace"] == id).map(|l| l["step"].as_str().unwrap().to_string()).collect();
    assert_eq!(steps, ["start", "started", "stop", "end"]);
    let end = voice_lines(&d).into_iter().find(|l| l["step"] == "end").unwrap();
    assert_eq!((&end["result"], &end["len"], &end["why"]), (&json!("final"), &json!(8), &json!("stop")));
}

/// One recording at a time; none without the app; the owner's only, but anybody may drop one.
#[tokio::test]
async fn one_at_a_time_and_only_the_owners() {
    let d = dev(|_| None).await;
    assert_eq!(Conn::ask(&d, true, json!({"cmd": "voice_start"})).await, json!({"ok": false, "error": "no_app"}));
    for cmd in ["voice_serve", "voice_start", "voice_stop"] {
        assert_eq!(Conn::ask(&d, false, json!({"cmd": cmd})).await, json!({"ok": false, "error": "owner only"}), "{cmd}");
    }
    let mut a = app(&d).await;
    let (mut s, id) = started(&d, &mut a, None).await;
    assert_eq!(Conn::ask(&d, true, json!({"cmd": "voice_start"})).await, json!({"ok": false, "error": "busy"}));
    // A stop of another number stops nothing.
    assert_eq!(Conn::ask(&d, true, json!({"cmd": "voice_stop", "id": "v00000000"})).await, json!({"ok": false, "error": "idle"}));
    assert_eq!(Conn::ask(&d, false, json!({"cmd": "voice_cancel"})).await, json!({"ok": true, "cancelled": id}));
    assert_eq!(a.next().await, json!({"op": "cancel", "id": id}));
    assert_eq!(s.next().await, json!({"ok": true, "id": id, "cancelled": true}));
    s.ends().await;
    assert_eq!(Conn::ask(&d, false, json!({"cmd": "voice_cancel"})).await, json!({"ok": true, "cancelled": null}));
    // Free again.
    let (_s, id2) = started(&d, &mut a, Some(5)).await;
    assert_ne!(id, id2);
}

/// Nobody stops it: after `max_s` the app is asked to stop, the asker gets the words, and the next stop gets them once.
#[tokio::test]
async fn it_stops_by_itself_after_max_and_the_words_wait_for_the_stop() {
    let d = dev(|_| None).await;
    let mut a = app(&d).await;
    let (mut s, id) = started(&d, &mut a, Some(1)).await;
    a.send(json!({"id": id, "ev": "partial", "text": "说了"})).await;
    assert_eq!(s.next().await["partial"], "说了");
    let asked = tokio::time::Instant::now();
    assert_eq!(a.next().await, json!({"op": "stop", "id": id}));
    assert!(asked.elapsed() < Duration::from_secs(3));
    a.send(json!({"id": id, "ev": "final", "text": "说了一句"})).await;
    let last = json!({"ok": true, "id": id, "final": "说了一句", "why": "timeout"});
    assert_eq!(s.next().await, last);
    assert_eq!(Conn::ask(&d, true, json!({"cmd": "voice_stop", "id": id})).await, last);
    assert_eq!(Conn::ask(&d, true, json!({"cmd": "voice_stop", "id": id})).await, json!({"ok": false, "error": "idle"}));
}

/// The app never gives the final words: what was heard last is the final, for the asker and the stop.
#[tokio::test]
async fn no_final_after_a_stop_settles_for_the_last_words() {
    let d = dev(|_| None).await;
    let mut a = app(&d).await;
    let (mut s, id) = started(&d, &mut a, None).await;
    a.send(json!({"id": id, "ev": "partial", "text": "最后听到的"})).await;
    assert_eq!(s.next().await["partial"], "最后听到的");
    let r = Conn::ask(&d, true, json!({"cmd": "voice_stop"})).await;
    assert_eq!(r, json!({"ok": true, "id": id, "final": "最后听到的", "why": "stop"}));
    assert_eq!(s.next().await, r);
    assert_eq!(a.next().await, json!({"op": "stop", "id": id}));
    assert_eq!(a.next().await, json!({"op": "cancel", "id": id}));
    assert!(voice_lines(&d).iter().any(|l| l["step"] == "no_final"));
}

/// The asker goes (Ctrl-C): the app drops the recording at once.
#[tokio::test]
async fn the_asker_going_drops_it() {
    let d = dev(|_| None).await;
    let mut a = app(&d).await;
    let (s, id) = started(&d, &mut a, None).await;
    drop(s);
    assert_eq!(a.next().await, json!({"op": "cancel", "id": id}));
    assert_eq!(d.svc.state.voice.live_id(), None);
    let end = voice_lines(&d).into_iter().rfind(|l| l["step"] == "end").unwrap();
    assert_eq!(end["result"], "gone");
}

/// What the app says no with goes to the asker as it is, before anything was heard; an app that never starts is given up.
#[tokio::test]
async fn refusals_and_a_start_that_never_comes() {
    let d = dev(|_| None).await;
    let mut a = app(&d).await;
    for code in ["denied", "asked", "busy", "off", "unavailable", "preparing"] {
        let mut s = Conn::open(&d, true).await;
        s.send(json!({"cmd": "voice_start"})).await;
        let id = a.next().await["id"].as_str().unwrap().to_string();
        a.send(json!({"id": id, "ev": "error", "error": code})).await;
        assert_eq!(s.next().await, json!({"ok": false, "error": code, "id": id}), "{code}");
        s.ends().await;
    }
    let mut s = Conn::open(&d, true).await;
    s.send(json!({"cmd": "voice_start"})).await;
    let id = a.next().await["id"].as_str().unwrap().to_string();
    assert_eq!(s.next().await, json!({"ok": false, "error": "timeout", "id": id}));
    assert_eq!(a.next().await, json!({"op": "cancel", "id": id}));
}

/// Cut off halfway (the microphone, the app quitting): the asker gets why, with what was heard.
#[tokio::test]
async fn cut_off_halfway_keeps_what_was_heard() {
    let d = dev(|_| None).await;
    let mut a = app(&d).await;
    let (mut s, id) = started(&d, &mut a, None).await;
    a.send(json!({"id": id, "ev": "partial", "text": "一半"})).await;
    assert_eq!(s.next().await["partial"], "一半");
    a.send(json!({"id": id, "ev": "error", "error": "interrupted"})).await;
    assert_eq!(s.next().await, json!({"ok": false, "error": "interrupted", "id": id, "final": "一半"}));
    let (mut s, id) = started(&d, &mut a, None).await;
    a.send(json!({"id": id, "ev": "partial", "text": "还在说"})).await;
    assert_eq!(s.next().await["partial"], "还在说");
    drop(a);
    assert_eq!(s.next().await, json!({"ok": false, "error": "app_gone", "id": id, "final": "还在说"}));
    assert_eq!(Conn::ask(&d, true, json!({"cmd": "voice_start"})).await, json!({"ok": false, "error": "no_app"}));
}

/// The app's newer connection takes over; the older one is let go.
#[tokio::test]
async fn a_newer_app_connection_takes_over() {
    let d = dev(|_| None).await;
    let mut old = app(&d).await;
    let mut a = app(&d).await;
    old.ends().await;
    let (_s, _id) = started(&d, &mut a, None).await;
}
