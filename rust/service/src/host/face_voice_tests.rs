//! Voices against a real center service on 127.0.0.1 (onboard spec §9 T5, T6, T12, T13; the backfill of 12-31), and with
//! none reached.

use super::*;
use crate::host::face::{run, Place, FILES_MAX};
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
    wav_at(24000, seconds, fill)
}

/// The same at `rate` Hz.
fn wav_at(rate: u32, seconds: f64, fill: u8) -> Vec<u8> {
    let data = (f64::from(rate) * seconds) as u32 * 2;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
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

/// A card for `device` put straight in (a draft: its number, device and status are enough).
async fn card_for(d: &To, device: &str) -> String {
    let id = match device {
        XIAOSAN => "hf-xiaosan2",
        XIAOBU => "hf-xiaobu22",
        TONY => "hf-tonytony",
        _ => "hf-somebody",
    };
    let card = json!({"v": 1, "id": id, "device": device, "status": "draft", "version": 1, "names": [{"name": "某位"}]});
    let mut c = open(d).await.unwrap();
    try_edit_with(&mut c, DOC, 1, &|doc: Value| {
        let mut doc = if doc.is_object() { doc } else { json!({"v": 1, "cards": {}}) };
        doc["cards"][id] = card.clone();
        Ok::<_, ()>(doc)
    })
    .await
    .unwrap()
    .unwrap();
    id.to_string()
}

/// The card of `device` in the center service.
async fn card_of(d: &To, device: &str) -> Value {
    face::card_of(&doc_of(d, DOC).await, device).unwrap_or_else(|| panic!("no card for {device}"))
}

fn names(list: &Value) -> Vec<String> {
    let mut n: Vec<String> = list["files"].as_object().map(|f| f.keys().cloned().collect()).unwrap_or_default();
    n.sort();
    n
}

fn got(r: &Value, k: &str) -> Vec<u8> {
    data_encoding::BASE64.decode(r["files"][k]["data"].as_str().unwrap_or_else(|| panic!("no {k}: {r}")).as_bytes()).unwrap()
}

#[tokio::test]
async fn voices_only_from_the_tts_device_and_for_a_card() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let ws: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    // No card for 小三 yet: refused, nothing written.
    let r = run(Some(&d), &place(t.path(), TTS), &round(XIAOSAN, &ws), 5).await;
    assert_eq!(r["error"], "no card", "{r}");
    assert!(doc_of(&d, DOC).await.is_null() && !has_pieces(&d, &ws[0]).await);
    let id = card_for(&d, XIAOSAN).await;
    // Tony's own device has no voice service: refused, nothing written.
    let before = doc_of(&d, DOC).await;
    let r = run(Some(&d), &place(t.path(), TONY), &round(XIAOSAN, &ws), 10).await;
    assert_eq!(r["error"], "not_voice_maker", "{r}");
    assert!(doc_of(&d, DOC).await == before && doc_of(&d, &voice_files_doc(&id)).await.is_null());
    assert!(!has_pieces(&d, &ws[0]).await);

    // The voice service's device: taken, on the card.
    let r = run(Some(&d), &place(t.path(), TTS), &round(XIAOSAN, &ws), 20).await;
    assert_eq!((r["ok"].clone(), r["voice"]["status"].clone(), r["center"].clone()), (json!(true), json!("candidates"), json!(true)), "{r}");
    assert_eq!((r["voice"]["candidates_by"].clone(), r["voice"]["candidates"][2]["by"].clone()), (json!(TTS), json!(TTS)));
    assert_eq!((r["voice"]["candidates"][0]["sha256"].clone(), r["voice"]["candidates"][0]["size"].clone()), (json!(sha_of(&ws[0])), json!(ws[0].len())));
    assert!(r.get("backfilled").is_none(), "{r}");
    let card = card_of(&d, XIAOSAN).await;
    assert_eq!((card["voice_round"]["candidates"][1]["sha256"].clone(), card["voice"].clone()), (json!(sha_of(&ws[1])), Value::Null), "the round on the card; no sample before a pick");
    assert!(doc_of(&d, DOC).await.get("voices").is_none(), "nothing kept by device");

    let anyone = place(t.path(), XIAOBU);
    let s = run(Some(&d), &anyone, &json!({"op": "show", "device": XIAOSAN}), 30).await;
    assert_eq!((s["ok"].clone(), s["card"]["id"].clone(), s["voice"]["version"].clone(), s["voice"]["status"].clone()), (json!(true), json!(id), json!(1), json!("candidates")), "{s}");
    assert!(s["card"]["voice"].is_null(), "the card's own key is the sample's: {s}");
    let g = run(Some(&d), &anyone, &json!({"op": "get", "device": XIAOSAN}), 30).await;
    assert_eq!((g["ok"].clone(), g["id"].clone(), g["center"].clone(), g["voice"]["status"].clone()), (json!(true), json!(id), json!(true), json!("candidates")), "{g}");
    assert_eq!((got(&g, "v1"), got(&g, "v3")), (ws[0].clone(), ws[2].clone()));
    assert_eq!(g["files"]["v2"]["mime"], "audio/wav");
    assert!(t.path().join(format!("home-{XIAOBU}/host-face/voice-{id}/v2.wav")).exists(), "kept here, by the card");
    let list = doc_of(&d, &voice_files_doc(&id)).await;
    assert_eq!((list["v"].clone(), list["id"].clone(), names(&list)), (json!(1), json!(id), vec!["v1".to_string(), "v2".into(), "v3".into()]));
    assert!(names(&doc_of(&d, &face_files(&id)).await).is_empty(), "not in the card's list");
    // A device with no card: as before.
    assert_eq!(run(Some(&d), &anyone, &json!({"op": "get", "device": TONY}), 30).await["error"], "no card");
    assert_eq!(run(Some(&d), &anyone, &json!({"op": "show", "device": TONY}), 30).await["error"], "no card");
}

fn face_files(id: &str) -> String {
    format!("host-face-{id}")
}

#[tokio::test]
async fn voices_check_the_wav() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let id = card_for(&d, XIAOSAN).await;
    let before = doc_of(&d, DOC).await;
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
    // One at most 1 MB, a voice sample's: 13 seconds at 44.1 kHz is past it; 15 at 24 kHz is not.
    let r = run(Some(&d), &tts, &round(XIAOSAN, &[wav(15.0, 3), wav_at(44100, 13.0, 1)]), 10).await;
    assert!((r["error"] == "not_wav") && r["n"] == 2 && r["message"].as_str().unwrap().contains("1 MB"), "{r}");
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
    assert!(doc_of(&d, DOC).await == before && doc_of(&d, &voice_files_doc(&id)).await.is_null(), "nothing written");
    assert!(!has_pieces(&d, &wav(8.0, 1)).await && !has_pieces(&d, &wav(8.0, 2)).await && !has_pieces(&d, &wav(15.0, 3)).await);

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
    let id = card_for(&d, XIAOSAN).await;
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
    let list = doc_of(&d, &voice_files_doc(&id)).await;
    assert_eq!(names(&list), ["v1", "v2"]);
    assert_eq!(list["files"]["v2"], json!({"mime": "audio/wav", "sha256": sha_of(&second[1]), "size": second[1].len(), "parts": second[1].len().div_ceil(CHUNK)}));
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), 30).await;
    assert_eq!((g["files"].as_object().unwrap().len(), got(&g, "v1")), (2, second[0].clone()), "{g}");
}

#[tokio::test]
async fn the_picked_one_is_the_cards_voice_and_the_one_before_is_kept() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let id = card_for(&d, XIAOSAN).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let first: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    run(Some(&d), &tts, &round(XIAOSAN, &first), 10).await;
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 2}), 20).await;
    assert_eq!(r["voice"]["status"], "picked", "{r}");
    assert_eq!(names(&doc_of(&d, &face_files(&id)).await), ["voice"]);

    // The owner wants another: a new round, version 2; the sample stays the first pick until the next.
    asked_again(&d, XIAOSAN, LATER).await;
    let second: Vec<Vec<u8>> = (21..=23).map(|n| wav(5.0, n)).collect();
    let r = run(Some(&d), &tts, &round(XIAOSAN, &second), 30).await;
    assert_eq!((r["voice"]["version"].clone(), r["voice"]["history"][0]["sha256"].clone(), r["voice"]["status"].clone()), (json!(2), json!(sha_of(&first[1])), json!("candidates")), "{r}");
    assert_eq!(r["card"]["voice"]["sha256"], sha_of(&first[1]));
    assert_eq!(doc_of(&d, &voice_files_doc(&id)).await["files"]["v3"]["sha256"], sha_of(&second[2]));
    assert!(has_pieces(&d, &first[1]).await, "the picked one is kept: the card names it");
    assert!(!has_pieces(&d, &first[0]).await && !has_pieces(&d, &first[2]).await, "the others of its round cleared");
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), 40).await;
    assert_eq!((got(&g, "voice"), got(&g, "v1")), (first[1].clone(), second[0].clone()));

    // Picked again: the first goes aside as voice-old; once more, and the first is gone, the second aside.
    run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 1}), 50).await;
    let files = doc_of(&d, &face_files(&id)).await["files"].clone();
    assert_eq!((files["voice"]["sha256"].clone(), files["voice-old"]["sha256"].clone()), (json!(sha_of(&second[0])), json!(sha_of(&first[1]))));
    asked_again(&d, XIAOSAN, "2099-06-01T00:00:00+09:00").await;
    let third = vec![wav(4.0, 31)];
    let r = run(Some(&d), &tts, &round(XIAOSAN, &third), 60).await;
    assert_eq!((r["voice"]["version"].clone(), r["voice"]["history"].as_array().unwrap().len()), (json!(3), 2), "{r}");
    assert!(!has_pieces(&d, &second[1]).await && has_pieces(&d, &second[0]).await);
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 1}), 70).await;
    assert_eq!(r["ok"], true, "{r}");
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), 80).await;
    assert_eq!((got(&g, "voice"), got(&g, "voice-old")), (third[0].clone(), second[0].clone()));
    assert!(!has_pieces(&d, &first[1]).await, "two back: cleared, as for any voice sample");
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
    let (tts, owner, tony) = (place(t.path(), TTS), place(t.path(), OWNER), place(t.path(), TONY));
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 1}), 10).await;
    assert_eq!(r["error"], "no card", "{r}");
    let r = run(Some(&d), &tony, &json!({"op": "draft", "card": three()}), 10).await;
    assert_eq!(r["ok"], true, "{r}");
    let id = r["card"]["id"].as_str().unwrap().to_string();
    assert_eq!(run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 1}), 10).await["error"], "state", "no round yet");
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
    let card = card_of(&d, TONY).await;
    assert_eq!((card["voice"]["sha256"].clone(), card["voice"]["mime"].clone(), card["voice"]["size"].clone(), card["voice"]["by"].clone()), (json!(sha_of(&ws[1])), json!("audio/wav"), json!(ws[1].len()), json!("owner")));
    assert_eq!((card["status"].clone(), card["picked"].clone()), (json!("draft"), Value::Null), "the face is not picked");
    let files = doc_of(&d, &face_files(&id)).await["files"].clone();
    assert_eq!(files["voice"], doc_of(&d, &voice_files_doc(&id)).await["files"]["v2"], "the pick is the candidate, not given again");

    // `show` has the sample on the card and the voice beside it; `get` the recordings.
    let s = run(Some(&d), &owner, &json!({"op": "show", "device": TONY}), 50).await;
    assert_eq!((s["card"]["voice"]["by"].clone(), s["card"]["status"].clone(), s["voice"]["status"].clone(), s["voice"]["picked"]["n"].clone()), (json!("owner"), json!("draft"), json!("picked"), json!(2)), "{s}");
    let g = run(Some(&d), &owner, &json!({"op": "get", "device": TONY}), 50).await;
    assert_eq!(g["id"], json!(id), "{g}");
    assert_eq!((got(&g, "voice"), got(&g, "v2")), (ws[1].clone(), ws[1].clone()));
    // The Host's own sample does not take the owner's place, before the seal too; the owner may.
    let mine = wav(5.0, 50);
    let r = run(Some(&d), &tony, &json!({"op": "voice", "file": data(&mine)}), 55).await;
    assert_eq!(r["error"], "voice_picked", "{r}");
    assert_eq!(card_of(&d, TONY).await["voice"]["sha256"], sha_of(&ws[1]));
    // Picking the face of a card with no candidates is still the card's own step.
    assert_eq!(run(Some(&d), &owner, &json!({"op": "pick", "device": TONY, "n": 1}), 60).await["error"], "state");
}

#[tokio::test]
async fn a_pick_past_what_the_card_holds_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let id = card_for(&d, XIAOSAN).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let ws = vec![wav(15.0, 1)];
    run(Some(&d), &tts, &round(XIAOSAN, &ws), 10).await;
    // The card's pictures take nearly all of its 3 MB.
    let mut c = open(&d).await.unwrap();
    let big = json!({"mime": "image/png", "sha256": "f".repeat(64), "size": FILES_MAX - 100_000, "parts": 1});
    try_edit_with(&mut c, &face_files(&id), 15, &|_| Ok::<_, ()>(json!({"v": 1, "id": id, "files": {"face": big}}))).await.unwrap().unwrap();
    let before = (doc_of(&d, DOC).await, doc_of(&d, &face_files(&id)).await);
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 1}), 20).await;
    assert_eq!((r["error"].clone(), r["max"].clone()), (json!("too_big"), json!(FILES_MAX)), "{r}");
    assert_eq!((doc_of(&d, DOC).await, doc_of(&d, &face_files(&id)).await), before);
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
    // A card first.
    let r = run(Some(&d), &tts, &fill(XIAOSAN, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!(r["error"], "no card", "{r}");
    let id = card_for(&d, XIAOSAN).await;
    card_for(&d, TONY).await;
    let before = doc_of(&d, DOC).await;
    // Not from the voice service's device.
    let r = run(Some(&d), &place(t.path(), TONY), &fill(XIAOSAN, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!(r["error"], "not_voice_maker", "{r}");
    // Another device with the voice service in the directory: still not 高桥's.
    tts_on(&d, XIAOBU).await;
    let r = run(Some(&d), &place(t.path(), XIAOBU), &fill(XIAOSAN, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!(r["error"], "backfill_maker", "{r}");
    // An eighth device.
    let r = run(Some(&d), &tts, &fill(TONY, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!(r["error"], "backfill_device", "{r}");
    // Only the one locked: never the three candidates.
    let r = run(Some(&d), &tts, &fill(XIAOSAN, &[locked.clone(), wav(8.0, 8)]), NOON).await;
    assert_eq!(r["error"], "usage", "{r}");
    // From 2027-01-15 on the way is shut.
    let r = run(Some(&d), &tts, &fill(XIAOSAN, std::slice::from_ref(&locked)), 1_799_938_800_000).await;
    assert_eq!(r["error"], "backfill_closed", "{r}");
    assert!(doc_of(&d, DOC).await == before && !has_pieces(&d, &locked).await, "nothing written");

    let r = run(Some(&d), &tts, &fill(XIAOSAN, std::slice::from_ref(&locked)), NOON).await;
    assert_eq!((r["ok"].clone(), r["backfilled"].clone(), r["voice"]["status"].clone()), (json!(true), json!(true), json!("picked")), "{r}");
    let p = &r["voice"]["picked"];
    assert_eq!((p["at"].clone(), p["by"].clone(), p["wx"].clone()), (json!("2026-12-30T21:50:00+09:00"), json!("owner"), json!("wx-1798634827-036936")), "{r}");
    assert_eq!((p["source"].clone(), p["sha256"].clone(), p["backfilled"]["by"].clone()), (json!("从 rapp-tts 原来的锁定补录"), json!(sha_of(&locked)), json!(TTS)));
    let card = card_of(&d, XIAOSAN).await;
    assert_eq!(card["voice"], json!({"sha256": sha_of(&locked), "mime": "audio/wav", "size": locked.len(), "at": "2026-12-30T21:50:00+09:00", "by": "owner"}), "the card's sample");
    let files = doc_of(&d, &face_files(&id)).await["files"].clone();
    assert_eq!((files.as_object().unwrap().len(), files["voice"]["sha256"].clone()), (1, json!(sha_of(&locked))), "only the voice: {files}");
    assert!(doc_of(&d, &voice_files_doc(&id)).await.is_null(), "no round");
    let g = run(Some(&d), &place(t.path(), XIAOBU), &json!({"op": "get", "device": XIAOSAN}), NOON).await;
    assert_eq!(got(&g, "voice"), locked);
    // What the audit line says.
    let e = backfill_event(XIAOSAN, TTS, &r);
    assert_eq!(e, json!({"device": XIAOSAN, "by": TTS, "sha256": sha_of(&locked), "at": "2026-12-30T21:50:00+09:00", "wx": "wx-1798634827-036936", "note": "和高桥 c1 相似 0.9877，东家 force 锁定"}));

    // Once only.
    let before = (doc_of(&d, DOC).await, doc_of(&d, &face_files(&id)).await);
    let again = wav(9.0, 9);
    let r = run(Some(&d), &tts, &fill(XIAOSAN, std::slice::from_ref(&again)), NOON + 1000).await;
    assert_eq!(r["error"], "backfill_done", "{r}");
    assert_eq!((doc_of(&d, DOC).await, doc_of(&d, &face_files(&id)).await), before);
    assert!(!has_pieces(&d, &again).await);

    // The first batch has its own hour and message; a round given before and not picked from goes.
    card_for(&d, XIAOBU).await;
    let cands: Vec<Vec<u8>> = (61..=63).map(|n| wav(5.0, n)).collect();
    run(Some(&d), &tts, &round(XIAOBU, &cands), NOON).await;
    let r = run(Some(&d), &tts, &fill(XIAOBU, &[wav(7.0, 10)]), NOON).await;
    assert_eq!((r["voice"]["picked"]["at"].clone(), r["voice"]["picked"]["wx"].clone(), r["voice"]["candidates"].clone()), (json!("2026-12-30T21:40:00+09:00"), json!("wx-1798634098-915336"), json!([])), "{r}");
    assert!(names(&doc_of(&d, &voice_files_doc("hf-xiaobu22")).await).is_empty());
    assert!(!has_pieces(&d, &cands[0]).await);
}

#[tokio::test]
async fn center_down_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (d, h) = center().await;
    tts_on(&d, TTS).await;
    card_for(&d, XIAOSAN).await;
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
    let id = card_for(&d, XIAOSAN).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let first: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    run(Some(&d), &tts, &round(XIAOSAN, &first), 10).await;
    assert_eq!(run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": XIAOSAN, "n": 2}), 20).await["ok"], true);
    let before = (doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(&id)).await);
    let second: Vec<Vec<u8>> = (41..=43).map(|n| wav(5.0, n)).collect();
    // The owner's pick stays: no new round, nothing goes up.
    let r = run(Some(&d), &tts, &round(XIAOSAN, &second), 30).await;
    assert_eq!(r["error"], "voice_picked", "{r}");
    assert_eq!((doc_of(&d, DOC).await, doc_of(&d, &voice_files_doc(&id)).await), before.clone());
    assert!(!has_pieces(&d, &second[0]).await);
    // Nor a backfill over it.
    let mut fill = round(XIAOSAN, &[wav(9.0, 44)]);
    fill["backfill"] = json!(true);
    assert_eq!(run(Some(&d), &tts, &fill, NOON).await["error"], "backfill_done");
    // Asked again before the pick: still the pick's.
    asked_again(&d, XIAOSAN, "2000-01-01T00:00:00+09:00").await;
    assert_eq!(run(Some(&d), &tts, &round(XIAOSAN, &second), 40).await["error"], "voice_picked");
    assert_eq!(doc_of(&d, &voice_files_doc(&id)).await, before.1);
    // Asked again after it: the new round, version 2.
    asked_again(&d, XIAOSAN, LATER).await;
    let r = run(Some(&d), &tts, &round(XIAOSAN, &second), 50).await;
    assert_eq!((r["ok"].clone(), r["voice"]["version"].clone(), r["voice"]["status"].clone()), (json!(true), json!(2), json!("candidates")), "{r}");
    // Once settled, never backfilled: not even with the pick gone into the history.
    let r = run(Some(&d), &tts, &fill, NOON).await;
    assert_eq!(r["error"], "backfill_done", "{r}");
    assert_eq!(card_of(&d, XIAOSAN).await["voice_round"]["candidates"][0]["sha256"], sha_of(&second[0]));
}

#[tokio::test]
async fn pick_copies_the_recording_by_its_sum() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    tts_on(&d, TTS).await;
    let id = card_for(&d, TONY).await;
    let (tts, owner) = (place(t.path(), TTS), place(t.path(), OWNER));
    let ws: Vec<Vec<u8>> = (1..=3).map(|n| wav(8.0, n)).collect();
    run(Some(&d), &tts, &round(TONY, &ws), 10).await;
    // The list's names are not the candidates' numbers: v1 and v2 swapped, v3 gone.
    let mut c = open(&d).await.unwrap();
    try_edit_with(&mut c, &voice_files_doc(&id), 15, &|mut list: Value| {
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
    assert_eq!(doc_of(&d, &face_files(&id)).await["files"]["voice"]["sha256"], sha_of(&ws[1]), "the one picked, by its sum");
    // A candidate whose recording is not listed: not picked, nothing written.
    let before = (doc_of(&d, DOC).await, doc_of(&d, &face_files(&id)).await);
    let r = run(Some(&d), &owner, &json!({"op": "pick", "voice": true, "device": TONY, "n": 3}), 30).await;
    assert_eq!((r["ok"].clone(), r["error"].clone()), (json!(false), json!("no_recording")), "{r}");
    assert_eq!((doc_of(&d, DOC).await, doc_of(&d, &face_files(&id)).await), before);
}

#[test]
fn a_round_at_most_five_mb() {
    let e = |size: usize| json!({"mime": "audio/wav", "sha256": "x", "size": size, "parts": 1});
    let five: Vec<(String, Value)> = (1..=5).map(|n| (format!("v{n}"), e(voice::VOICE_MAX))).collect();
    assert_eq!(round_files(&five).unwrap().len(), 5, "five of 1 MB fit");
    let mut more = five.clone();
    more[4].1 = e(voice::VOICE_MAX + 1);
    let r = round_files(&more).unwrap_err();
    assert_eq!((r["error"].clone(), r["max"].clone()), (json!("too_big"), json!(5 << 20)));
}

#[test]
fn refused_backfills_are_logged() {
    let fill = json!({"op": "voices", "backfill": true});
    for e in ["backfill_device", "backfill_done", "backfill_closed", "backfill_maker", "not_voice_maker"] {
        let r = json!({"ok": false, "error": e});
        assert_eq!(backfill_refused(XIAOSAN, TONY, &fill, &r), Some(json!({"device": XIAOSAN, "by": TONY, "error": e})), "{e}");
    }
    assert_eq!(backfill_refused(XIAOSAN, TTS, &fill, &json!({"ok": true, "backfilled": true})), None, "taken");
    assert_eq!(backfill_refused(XIAOSAN, TTS, &fill, &json!({"ok": false, "error": "center_down"})), None, "not a refusal");
    assert_eq!(backfill_refused(XIAOSAN, TTS, &json!({"op": "voices"}), &json!({"ok": false, "error": "not_voice_maker"})), None, "not a backfill");
}
