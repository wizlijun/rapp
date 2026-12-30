//! Voices against a real center service on 127.0.0.1 (onboard spec §9 T5, T6, T12, T13; the backfill of 12-31), and with
//! none reached.

use super::*;
use crate::host::face::{run, Place};
use crate::outbox::DialErr;
use std::net::SocketAddr;
use std::path::Path;
use crate::center_doc::open;
use std::sync::{Arc, Mutex};
use tokio::net::{TcpListener, TcpStream};

/// Reaches whatever address is set, or nothing.
#[derive(Clone, Default)]
struct To(Arc<Mutex<Option<SocketAddr>>>);

impl Dial for To {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        let addr = *self.0.lock().unwrap();
        let Some(addr) = addr else { return Err(DialErr::Down("refused")) };
        TcpStream::connect(addr).await.map(|t| Box::new(t) as rapp_conn::Pipe).map_err(|_| DialErr::Down("refused"))
    }
}

async fn center() -> (To, tokio::task::JoinHandle<anyhow::Result<()>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let h = tokio::spawn(rapp_center::serve_with_log(rapp_center::Config::default(), l, rapp_center::Log::new(|_| {})));
    (To(Arc::new(Mutex::new(Some(addr)))), h)
}

/// The device whose Host keeps the voice service (高桥's).
const TTS: &str = "537063009";
const TONY: &str = "591813612";
const XIAOSAN: &str = "785642303";
const XIAOBU: &str = "183996212";
const OWNER: &str = "250068177";
const TEXT: &str = "你好，我是小三。今天的活我接了，做完第一时间告诉你。有拿不准的地方，我会先来问。";
/// 2026-12-31T12:00:00+09:00, in milliseconds.
const NOON: u64 = 1_798_686_000_000;

fn place(t: &Path, me: &str) -> Place {
    Place { home: t.join(format!("home-{me}")), me: me.into(), host_dir: None }
}

/// The voice service of `device` put in the directory.
async fn tts_on(d: &To, device: &str) {
    let rec = json!({"device": device, "name": "tts", "title": "念字", "does": "按描述造声音，把字念出来", "runs_in": {"term": "tts"}, "check": {"term": "tts"}});
    let s = open(d).await.unwrap().put_json(&format!("/who/v1/entry/{}", rapp_who::svc_id(device, "tts")), &rec).await.unwrap();
    assert_eq!(s, 200);
}

/// A WAV of 24000 Hz, one channel, 16 bits: the 44-byte header, then `seconds` of the byte `fill` (each its own sum).
fn wav(seconds: f64, fill: u8) -> Vec<u8> {
    let data = (24000.0 * seconds) as u32 * 2;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(24000u32.to_le_bytes());
    b.extend(48000u32.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    b.resize(44 + data as usize, fill);
    b
}

fn data(b: &[u8]) -> Value {
    json!({"data": data_encoding::BASE64.encode(b)})
}

fn round(device: &str, wavs: &[Vec<u8>]) -> Value {
    json!({"op": "voices", "device": device, "files": wavs.iter().map(|w| data(w)).collect::<Vec<_>>(), "text": TEXT, "desc": "二十出头的男声，明亮，语速偏快"})
}

/// The owner asked for three more voices for `device` at `at`, as `rapp host onboard again` keeps it.
async fn asked_again(d: &To, device: &str, at: &str) {
    let mut c = open(d).await.unwrap();
    try_edit_with(&mut c, crate::host::onboard::DOC, 1, &|doc: Value| {
        let mut doc = if doc.is_object() { doc } else { json!({"v": 1, "tasks": {}}) };
        doc["tasks"][device]["again"]["voice"] = json!(at);
        Ok::<_, ()>(doc)
    })
    .await
    .unwrap()
    .unwrap();
}

/// Long after any pick in these tests.
const LATER: &str = "2099-01-01T00:00:00+09:00";

async fn doc_of(d: &To, name: &str) -> Value {
    get_with(&mut open(d).await.unwrap(), name).await.unwrap().1
}

/// Whether the first piece of the recording `b` is in the center service.
async fn has_pieces(d: &To, b: &[u8]) -> bool {
    doc_of(d, &chunk_doc(&sha_of(b), 0)).await.is_object()
}

fn got(r: &Value, k: &str) -> Vec<u8> {
    data_encoding::BASE64.decode(r["files"][k]["data"].as_str().unwrap_or_else(|| panic!("no {k}: {r}")).as_bytes()).unwrap()
}

#[tokio::test]
async fn voices_only_from_the_tts_device() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let ws: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    // Tony's own device has no voice service: refused, nothing written.
    let r = run(Some(&d), &place(t.path(), TONY), &round(XIAOSAN, &ws), 10).await;
    assert_eq!(r["error"], "not_voice_maker", "{r}");
    assert!(doc_of(&d, DOC).await.is_null() && doc_of(&d, &voice_files_doc(XIAOSAN)).await.is_null());
    assert!(!has_pieces(&d, &ws[0]).await);

    // The voice service's device: taken, with no card for 小三 yet.
    let r = run(Some(&d), &place(t.path(), TTS), &round(XIAOSAN, &ws), 20).await;
    assert_eq!((r["ok"].clone(), r["voice"]["status"].clone(), r["center"].clone()), (json!(true), json!("candidates"), json!(true)), "{r}");
    assert_eq!((r["voice"]["candidates_by"].clone(), r["voice"]["candidates"][2]["by"].clone()), (json!(TTS), json!(TTS)));
    assert_eq!(r["voice"]["candidates"][0]["sha256"], sha_of(&ws[0]));
    assert!(r.get("backfilled").is_none(), "{r}");
    assert_eq!(voices_doc(&doc_of(&d, DOC).await)[XIAOSAN]["status"], "candidates");

    let anyone = place(t.path(), XIAOBU);
    let s = run(Some(&d), &anyone, &json!({"op": "show", "device": XIAOSAN}), 30).await;
    assert_eq!((s["ok"].clone(), s["card"].clone(), s["voice"]["version"].clone()), (json!(true), Value::Null, json!(1)), "{s}");
    let g = run(Some(&d), &anyone, &json!({"op": "get", "device": XIAOSAN}), 30).await;
    assert_eq!((g["ok"].clone(), g["id"].clone(), g["center"].clone(), g["voice"]["status"].clone()), (json!(true), Value::Null, json!(true), json!("candidates")), "{g}");
    assert_eq!((got(&g, "v1"), got(&g, "v3")), (ws[0].clone(), ws[2].clone()));
    assert_eq!(g["files"]["v2"]["mime"], "audio/wav");
    assert!(t.path().join(format!("home-{XIAOBU}/host-face/voice-{XIAOSAN}/v2.wav")).exists(), "kept here, by the device");
    // A device with neither card nor voice: as before.
    assert_eq!(run(Some(&d), &anyone, &json!({"op": "get", "device": TONY}), 30).await["error"], "no card");
    assert_eq!(run(Some(&d), &anyone, &json!({"op": "show", "device": TONY}), 30).await["error"], "no card");
}

#[tokio::test]
async fn voices_check_the_wav() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let tts = place(t.path(), TTS);
    let mut stereo = wav(8.0, 1);
    stereo[22] = 2;
    let r = run(Some(&d), &tts, &round(XIAOSAN, &[wav(8.0, 2), stereo]), 10).await;
    assert_eq!((r["error"].clone(), r["n"].clone()), (json!("not_wav"), json!(2)), "{r}");
    assert!(r["message"].as_str().unwrap().contains("单声道"), "{r}");
    let r = run(Some(&d), &tts, &round(XIAOSAN, &[wav(2.0, 1)]), 10).await;
    assert!((r["error"] == "not_wav") && r["message"].as_str().unwrap().contains("要 3 到 15 秒"), "{r}");
    let r = run(Some(&d), &tts, &round(XIAOSAN, &[wav(16.0, 1)]), 10).await;
    assert_eq!(r["error"], "not_wav", "{r}");
    let r = run(Some(&d), &tts, &round(XIAOSAN, &[b"ID3 an mp3".to_vec()]), 10).await;
    assert_eq!(r["error"], "not_wav", "{r}");
    let six: Vec<Vec<u8>> = (1..=6).map(|n| wav(3.0, n)).collect();
    assert_eq!(run(Some(&d), &tts, &round(XIAOSAN, &six), 10).await["error"], "usage");
    assert_eq!(run(Some(&d), &tts, &round(XIAOSAN, &[]), 10).await["error"], "usage");
    let mut no_text = round(XIAOSAN, &[wav(8.0, 1)]);
    no_text["text"] = json!(" ");
    assert_eq!(run(Some(&d), &tts, &no_text, 10).await["error"], "usage");
    let mut no_desc = round(XIAOSAN, &[wav(8.0, 1)]);
    no_desc["desc"] = Value::Null;
    assert_eq!(run(Some(&d), &tts, &no_desc, 10).await["error"], "usage");
    let mut meta = round(XIAOSAN, &[wav(8.0, 1), wav(8.0, 2)]);
    meta["meta"] = json!([{"too_close": false}]);
    assert_eq!(run(Some(&d), &tts, &meta, 10).await["error"], "usage", "one meta for each");
    let mut bad = round(XIAOSAN, &[wav(8.0, 1)]);
    bad["files"][0]["data"] = json!("not base64 at all!");
    assert_eq!(run(Some(&d), &tts, &bad, 10).await["error"], "usage");
    assert!(doc_of(&d, DOC).await.is_null() && doc_of(&d, &voice_files_doc(XIAOSAN)).await.is_null(), "nothing written");
    assert!(!has_pieces(&d, &wav(8.0, 1)).await && !has_pieces(&d, &wav(8.0, 2)).await);

    // The voice service's meta goes with each, in order.
    let mut ok = round(XIAOSAN, &[wav(3.0, 1), wav(15.0, 2)]);
    ok["meta"] = json!([{"made_by": {"service": "rapp-tts", "seed": 7}, "closest": {"device": XIAOBU, "name": "小布", "similarity": 0.41}, "too_close": false}, null]);
    let r = run(Some(&d), &tts, &ok, 20).await;
    let c = &r["voice"]["candidates"];
    assert_eq!((c[0]["made_by"]["seed"].clone(), c[0]["closest"]["name"].clone(), c[1]["seconds"].clone(), c[1]["too_close"].clone()), (json!(7), json!("小布"), json!(15.0), Value::Null), "{r}");
}

#[tokio::test]
async fn a_second_round_drops_the_first() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let tts = place(t.path(), TTS);
    let first: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    let second: Vec<Vec<u8>> = (11..=12).map(|n| wav(6.0, n)).collect();
    assert_eq!(run(Some(&d), &tts, &round(XIAOSAN, &first), 10).await["ok"], true);
    let r = run(Some(&d), &tts, &round(XIAOSAN, &second), 20).await;
    assert_eq!((r["voice"]["version"].clone(), r["voice"]["candidates"].as_array().unwrap().len()), (json!(1), 2), "{r}");
    for w in &first {
        assert!(!has_pieces(&d, w).await, "the first round's pieces cleared");
    }
    assert!(has_pieces(&d, &second[1]).await);
    let list = doc_of(&d, &voice_files_doc(XIAOSAN)).await;
    assert_eq!((list["v"].clone(), list["device"].clone()), (json!(1), json!(XIAOSAN)));
    let mut names: Vec<&String> = list["files"].as_object().unwrap().keys().collect();
    names.sort();
    assert_eq!(names, ["v1", "v2"]);
    assert_eq!(list["files"]["v2"], json!({"mime": "audio/wav", "sha256": sha_of(&second[1]), "size": second[1].len(), "parts": second[1].len().div_ceil(CHUNK)}));
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), 30).await;
    assert_eq!((g["files"].as_object().unwrap().len(), got(&g, "v1")), (2, second[0].clone()), "{g}");
}

#[tokio::test]
async fn a_new_round_keeps_the_picked_and_history_pieces() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let first: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    run(Some(&d), &tts, &round(XIAOSAN, &first), 10).await;
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 2}), 20).await;
    assert_eq!(r["voice"]["status"], "picked", "{r}");

    // The owner wants another: a new round, version 2; the first pick kept as vh1, its pieces too.
    asked_again(&d, XIAOSAN, LATER).await;
    let second: Vec<Vec<u8>> = (21..=23).map(|n| wav(5.0, n)).collect();
    let r = run(Some(&d), &tts, &round(XIAOSAN, &second), 30).await;
    assert_eq!((r["voice"]["version"].clone(), r["voice"]["history"][0]["sha256"].clone()), (json!(2), json!(sha_of(&first[1]))), "{r}");
    let files = doc_of(&d, &voice_files_doc(XIAOSAN)).await["files"].clone();
    assert!(files.get("voice").is_none(), "{files}");
    assert_eq!(files["vh1"]["sha256"], sha_of(&first[1]));
    assert_eq!(files["v3"]["sha256"], sha_of(&second[2]));
    assert!(has_pieces(&d, &first[1]).await, "the picked one is kept");
    assert!(!has_pieces(&d, &first[0]).await && !has_pieces(&d, &first[2]).await, "the others of its round cleared");
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), 40).await;
    assert_eq!(got(&g, "vh1"), first[1], "the old recording still there");

    // Picked again and once more: two in the history, each recording kept.
    run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 1}), 50).await;
    let third = vec![wav(4.0, 31)];
    let r = run(Some(&d), &tts, &round(XIAOSAN, &third), 60).await;
    assert_eq!((r["voice"]["version"].clone(), r["voice"]["history"].as_array().unwrap().len()), (json!(3), 2), "{r}");
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), 70).await;
    assert_eq!((got(&g, "vh1"), got(&g, "vh2"), got(&g, "v1")), (first[1].clone(), second[0].clone(), third[0].clone()));
    assert!(!has_pieces(&d, &second[1]).await && has_pieces(&d, &second[0]).await);
}

/// A card for Tony drafted by his own device (host-face spec §3.2).
fn three() -> Value {
    json!({
        "names": [{"name": "托尼 A", "from": "2026-12-30"}],
        "body": {"sex": "male", "age": [30, 35], "skin": 4, "height": "short", "build": "sturdy"},
        "slow": {"hair": {"silhouette": "buzz cut", "color": "black"}, "mark": {"kind": "scar"}, "emblems": ["a palm-sized robot on the left shoulder"]},
        "options": [
            {},
            {"slow": {"hair": {"silhouette": "short curls", "color": "black"}, "mark": {"kind": "round glasses"}, "emblems": ["a robot on the shoulder", "a wrench"]}},
            {"slow": {"hair": {"silhouette": "middle part", "color": "black"}, "mark": {"kind": "grey streak"}}}
        ]
    })
}

#[tokio::test]
async fn pick_voice() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 1}), 10).await;
    assert_eq!(r["error"], "no voice", "{r}");
    let r = run(Some(&d), &place(t.path(), TONY), &json!({"op": "draft", "card": three()}), 10).await;
    assert_eq!(r["ok"], true, "{r}");
    let ws: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    run(Some(&d), &tts, &round(TONY, &ws), 20).await;
    let before = doc_of(&d, DOC).await;
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 4}), 30).await;
    assert_eq!(r["error"], "usage", "{r}");
    assert_eq!(run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY}), 30).await["error"], "usage");
    assert_eq!(doc_of(&d, DOC).await, before);

    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 2}), 40).await;
    assert_eq!((r["ok"].clone(), r["voice"]["status"].clone(), r["voice"]["picked"]["by"].clone()), (json!(true), json!("picked"), json!("owner")), "{r}");
    assert_eq!(r["voice"]["picked"]["sha256"], sha_of(&ws[1]));
    assert_eq!(doc_of(&d, DOC).await["cards"], before["cards"], "the card as it was: the face is not picked");
    let files = doc_of(&d, &voice_files_doc(TONY)).await["files"].clone();
    assert_eq!(files["voice"], files["v2"], "the pick is the candidate, not given again");

    // `show` has the voice on the card; `get` has the card's pictures (none yet) and the recordings.
    let s = run(Some(&d), &owner, &json!({"op": "show", "device": TONY}), 50).await;
    assert_eq!((s["card"]["voice"]["status"].clone(), s["card"]["status"].clone(), s["voice"]["status"].clone()), (json!("picked"), json!("draft"), json!("picked")), "{s}");
    let g = run(Some(&d), &owner, &json!({"op": "get", "device": TONY}), 50).await;
    assert!(g["id"].as_str().unwrap().starts_with("hf-"), "{g}");
    assert_eq!(got(&g, "voice"), ws[1]);
    // Picking the face of a card with no candidates is still the card's own step.
    assert_eq!(run(Some(&d), &owner, &json!({"op": "pick", "device": TONY, "n": 1}), 60).await["error"], "state");
}

#[tokio::test]
async fn backfill_only_once_and_only_the_seven() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let tts = place(t.path(), TTS);
    let locked = wav(9.2, 7);
    let fill = |device: &str, wavs: &[Vec<u8>]| {
        let mut c = round(device, wavs);
        c["backfill"] = json!(true);
        c["note"] = json!("和高桥 c1 相似 0.9877，东家 force 锁定");
        c
    };
    // Not from the voice service's device.
    let r = run(Some(&d), &place(t.path(), TONY), &fill(XIAOSAN, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!(r["error"], "not_voice_maker", "{r}");
    // An eighth device.
    let r = run(Some(&d), &tts, &fill(TONY, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!(r["error"], "backfill_device", "{r}");
    // Only the one locked: never the three candidates.
    let r = run(Some(&d), &tts, &fill(XIAOSAN, &[locked.clone(), wav(8.0, 8)]), NOON).await;
    assert_eq!(r["error"], "usage", "{r}");
    // From 2027-01-15 on the way is shut.
    let r = run(Some(&d), &tts, &fill(XIAOSAN, std::slice::from_ref(&locked)), 1_799_938_800_000).await;
    assert_eq!(r["error"], "backfill_closed", "{r}");
    assert!(doc_of(&d, DOC).await.is_null() && !has_pieces(&d, &locked).await, "nothing written");

    let r = run(Some(&d), &tts, &fill(XIAOSAN, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!((r["ok"].clone(), r["backfilled"].clone(), r["voice"]["status"].clone()), (json!(true), json!(true), json!("picked")), "{r}");
    let p = &r["voice"]["picked"];
    assert_eq!((p["at"].clone(), p["by"].clone(), p["wx"].clone()), (json!("2026-12-30T21:50:00+09:00"), json!("owner"), json!("wx-1798634827-036936")), "{r}");
    assert_eq!((p["source"].clone(), p["sha256"].clone(), p["backfilled"]["by"].clone()), (json!("从 rapp-tts 原来的锁定补录"), json!(sha_of(&locked)), json!(TTS)));
    let files = doc_of(&d, &voice_files_doc(XIAOSAN)).await["files"].clone();
    assert_eq!((files.as_object().unwrap().len(), files["voice"]["sha256"].clone()), (1, json!(sha_of(&locked))), "only the voice: {files}");
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), NOON).await;
    assert_eq!(got(&g, "voice"), locked);
    // What the audit line says.
    let e = backfill_event(XIAOSAN, TTS, &r);
    assert_eq!(e, json!({"device": XIAOSAN, "by": TTS, "sha256": sha_of(&locked), "at": "2026-12-30T21:50:00+09:00", "wx": "wx-1798634827-036936", "note": "和高桥 c1 相似 0.9877，东家 force 锁定"}));

    // Once only.
    let before = (doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(XIAOSAN)).await);
    let again = wav(9.0, 9);
    let r = run(Some(&d), &tts, &fill(XIAOSAN, std::slice::from_ref(&again)), NOON + 1000).await;
    assert_eq!(r["error"], "backfill_done", "{r}");
    assert_eq!((doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(XIAOSAN)).await), before);
    assert!(!has_pieces(&d, &again).await);

    // The first batch has its own hour and message.
    let r = run(Some(&d), &tts, &fill(XIAOBU, &[wav(7.0, 10)]), NOON).await;
    assert_eq!((r["voice"]["picked"]["at"].clone(), r["voice"]["picked"]["wx"].clone()), (json!("2026-12-30T21:40:00+09:00"), json!("wx-1798634098-915336")), "{r}");
}

#[tokio::test]
async fn center_down_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (d, h) = center().await;
    tts_on(&d, TTS).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let ws: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    assert_eq!(run(Some(&d), &tts, &round(XIAOSAN, &ws), 10).await["ok"], true);
    assert_eq!(run(Some(&d), &owner, &json!({"op": "get", "device": XIAOSAN}), 20).await["center"], true);
    h.abort();
    *d.0.lock().unwrap() = None;
    let snap = |p: &Path| std::fs::read(p).unwrap();
    let cards = t.path().join(format!("home-{OWNER}/host-face/cards.json"));
    let a = snap(&cards);
    let r = run(Some(&d), &tts, &round(XIAOSAN, &ws), 30).await;
    assert_eq!(r["error"], "center_down", "{r}");
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 1}), 30).await;
    assert_eq!(r["error"], "center_down", "{r}");
    assert_eq!(run(None::<&To>, &tts, &round(XIAOSAN, &ws), 30).await["error"], "no_center");
    assert_eq!(run(None::<&To>, &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 1}), 30).await["error"], "no_center");
    // Read from the copy here: the voice and its recordings.
    let s = run(Some(&d), &owner, &json!({"op": "show", "device": XIAOSAN}), 40).await;
    assert_eq!((s["center"].clone(), s["voice"]["status"].clone()), (json!(false), json!("candidates")), "{s}");
    let g = run(Some(&d), &owner, &json!({"op": "get", "device": XIAOSAN}), 40).await;
    assert_eq!((g["center"].clone(), got(&g, "v2")), (json!(false), ws[1].clone()), "{g}");
    assert_eq!(snap(&cards), a, "nothing written here either");
}

#[tokio::test]
async fn a_picked_voice_takes_no_round_until_asked_again() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let first: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    run(Some(&d), &tts, &round(XIAOSAN, &first), 10).await;
    assert_eq!(run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 2}), 20).await["ok"], true);
    let before = (doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(XIAOSAN)).await);
    let second: Vec<Vec<u8>> = (41..=43).map(|n| wav(5.0, n)).collect();
    // The owner's pick stays: no new round, nothing goes up.
    let r = run(Some(&d), &tts, &round(XIAOSAN, &second), 30).await;
    assert_eq!(r["error"], "voice_picked", "{r}");
    assert_eq!((doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(XIAOSAN)).await), before.clone());
    assert!(!has_pieces(&d, &second[0]).await);
    // Nor a backfill over it.
    let mut fill = round(XIAOSAN, &[wav(9.0, 44)]);
    fill["backfill"] = json!(true);
    assert_eq!(run(Some(&d), &tts, &fill, NOON).await["error"], "backfill_done");
    // Asked again before the pick: still the pick's.
    asked_again(&d, XIAOSAN, "2000-01-01T00:00:00+09:00").await;
    assert_eq!(run(Some(&d), &tts, &round(XIAOSAN, &second), 40).await["error"], "voice_picked");
    assert_eq!(doc_of(&d, &voice_files_doc(XIAOSAN)).await, before.1);
    // Asked again after it: the new round, version 2.
    asked_again(&d, XIAOSAN, LATER).await;
    let r = run(Some(&d), &tts, &round(XIAOSAN, &second), 50).await;
    assert_eq!((r["ok"].clone(), r["voice"]["version"].clone(), r["voice"]["status"].clone()), (json!(true), json!(2), json!("candidates")), "{r}");
    // Once settled, never backfilled: not even with the pick gone into the history.
    let r = run(Some(&d), &tts, &fill, NOON).await;
    assert_eq!(r["error"], "backfill_done", "{r}");
    assert_eq!(voices_doc(&doc_of(&d, DOC).await)[XIAOSAN]["candidates"][0]["sha256"], sha_of(&second[0]));
}

#[tokio::test]
async fn pick_copies_the_recording_by_its_sum() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let ws: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    run(Some(&d), &tts, &round(TONY, &ws), 10).await;
    // The list's names are not the candidates' numbers: v1 and v2 swapped, v3 gone.
    let mut c = open(&d).await.unwrap();
    try_edit_with(&mut c, &voice_files_doc(TONY), 15, &|mut list: Value| {
        let (a, b) = (list["files"]["v1"].clone(), list["files"]["v2"].clone());
        (list["files"]["v1"], list["files"]["v2"]) = (b, a);
        list["files"].as_object_mut().unwrap().remove("v3");
        Ok::<_, ()>(list)
    })
    .await
    .unwrap()
    .unwrap();
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 2}), 20).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(doc_of(&d, &voice_files_doc(TONY)).await["files"]["voice"]["sha256"], sha_of(&ws[1]), "the one picked, by its sum");
    // A candidate whose recording is not listed: not picked, nothing written.
    let before = (doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(TONY)).await);
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 3}), 30).await;
    assert_eq!((r["ok"].clone(), r["error"].clone()), (json!(false), json!("no_recording")), "{r}");
    assert_eq!((doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(TONY)).await), before);
}

#[test]
fn the_pieces_cleared_after_a_round() {
    let e = |sha: &str| json!({"mime": "audio/wav", "sha256": sha, "size": 10, "parts": 1});
    let old = json!({"files": {"v1": e("aaaaaaaaaaaaaaaa1"), "v2": e("aaaaaaaaaaaaaaaa2"), "voice": e("aaaaaaaaaaaaaaaa2"), "vh1": e("aaaaaaaaaaaaaaaa9"), "v3": e("aaaaaaaaaaaaaaaa3")}});
    let new = json!({"files": {"v1": e("bbbbbbbbbbbbbbbb1"), "vh1": e("aaaaaaaaaaaaaaaa9")}});
    // The pick is the section's even when the list written no longer has it (a pick that came between).
    let section = json!({"status": "candidates", "picked": {"sha256": "aaaaaaaaaaaaaaaa2"}, "history": [{"sha256": "aaaaaaaaaaaaaaaa3"}]});
    let mut cleared = to_clear(&old, &new, Some(&section));
    cleared.sort();
    assert_eq!(cleared, ["aaaaaaaaaaaaaaaa1"]);
    let mut cleared = to_clear(&old, &new, None);
    cleared.sort();
    assert_eq!(cleared, ["aaaaaaaaaaaaaaaa1", "aaaaaaaaaaaaaaaa2", "aaaaaaaaaaaaaaaa3"]);

    // The list after a round, from the list as it is now: a pick under its version, the candidates replaced.
    let now = json!({"files": {"v1": e("aaaaaaaaaaaaaaaa1"), "v2": e("aaaaaaaaaaaaaaaa2"), "voice": e("aaaaaaaaaaaaaaaa2")}});
    let f = files_after(&now, Some(1), &[("v1".into(), e("c1"))]).unwrap();
    let mut names: Vec<&String> = f.keys().collect();
    names.sort();
    assert_eq!(names, ["v1", "vh1"]);
    assert_eq!(f["v1"]["sha256"], "c1");
    // No pick moved: a pick that came between stays where it is.
    let f = files_after(&now, None, &[("v1".into(), e("c1"))]).unwrap();
    assert_eq!(f["voice"]["sha256"], "aaaaaaaaaaaaaaaa2");
    let big = json!({"mime": "audio/wav", "sha256": "x", "size": VOICE_FILES_MAX + 1, "parts": 1});
    assert_eq!(files_after(&now, None, &[("v1".into(), big)]).unwrap_err(), "too_big");
}

#[test]
fn refused_backfills_are_logged() {
    let fill = json!({"op": "voices", "backfill": true});
    for e in ["backfill_device", "backfill_done", "backfill_closed", "not_voice_maker"] {
        let r = json!({"ok": false, "error": e});
        assert_eq!(backfill_refused(XIAOSAN, TONY, &fill, &r), Some(json!({"device": XIAOSAN, "by": TONY, "error": e})), "{e}");
    }
    assert_eq!(backfill_refused(XIAOSAN, TTS, &fill, &json!({"ok": true, "backfilled": true})), None, "taken");
    assert_eq!(backfill_refused(XIAOSAN, TTS, &fill, &json!({"ok": false, "error": "center_down"})), None, "not a refusal");
    assert_eq!(backfill_refused(XIAOSAN, TTS, &json!({"op": "voices"}), &json!({"ok": false, "error": "not_voice_maker"})), None, "not a backfill");
}
