//! The cards against a real center service on 127.0.0.1 (host-face spec §9 F1's checks), and with none reached.

use super::*;
use crate::host::center_test::{center, To};
use crate::outbox::DialErr;
use std::net::SocketAddr;
use tokio::net::TcpStream;

const TONY: &str = "591813612";
const XIAOSAN: &str = "785642303";
const XIAOBU: &str = "183996212";

fn place(t: &Path, me: &str, host: bool) -> Place {
    Place { home: t.join("home"), me: me.into(), host_dir: host.then(|| t.join("host")) }
}

/// A made-up PNG of `len` bytes: the signature and an IHDR of `w` × `h`, then `fill`.
fn png(w: u32, h: u32, fill: u8, len: usize) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
    b.extend(b"IHDR");
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.resize(len.max(b.len()), fill);
    b
}

fn data(b: &[u8]) -> Value {
    json!({"data": data_encoding::BASE64.encode(b)})
}

/// Tony A's draft with three candidates (spec §3.2), no number, no colour.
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

/// 小布's sealed card put straight into the center service.
async fn seed_xiaobu(d: &To) {
    let card = json!({
        "v": 1, "id": "hf-xiaobu22", "device": XIAOBU, "names": [{"name": "小布", "from": "2026-12-28"}], "status": "sealed", "version": 1,
        "style": {"key": "squad-3d-v1"}, "color": "#2F6FB5",
        "body": {"sex": "female", "age": [25, 30], "skin": 3, "height": "tall", "build": "lean"},
        "slow": {"hair": {"silhouette": "side part", "color": "brown"}, "mark": {"kind": "hairpin"}, "emblems": ["a clipboard"]}
    });
    let mut c = open(d).await.unwrap();
    try_edit_with(&mut c, DOC, 1, &|_| Ok::<_, ()>(json!({"v": 1, "cards": {"hf-xiaobu22": card}}))).await.unwrap().unwrap();
}

async fn doc_of(d: &To) -> Value {
    get_with(&mut open(d).await.unwrap(), DOC).await.unwrap().1
}

#[tokio::test]
async fn tony_from_draft_to_sealed() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed_xiaobu(&d).await;
    let host = place(t.path(), TONY, true);
    let r = run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 10).await;
    assert_eq!(r["ok"], true, "{r}");
    let id = r["card"]["id"].as_str().unwrap().to_string();
    assert!(face::is_id(&id), "the card's own number, not the device's: {id}");
    assert!(t.path().join("host/.rapp-host/face/card.json").exists(), "the Host's own copy");
    assert!(t.path().join("home/host-face/cards.json").exists());

    // 小三 draws the three candidates.
    let artist = place(t.path(), XIAOSAN, false);
    let cs: Vec<Vec<u8>> = (1..=3).map(|n| png(1536, 2048, n, 400 * 1024)).collect();
    let r = run(Some(&d), &artist, &json!({"op": "candidates", "device": TONY, "files": cs.iter().map(|c| data(c)).collect::<Vec<_>>()}), 20).await;
    assert_eq!((r["ok"].clone(), r["card"]["status"].clone()), (json!(true), json!("candidates")), "{r}");
    assert_eq!(r["card"]["candidates_by"]["by"], XIAOSAN, "who wrote it is kept");

    // The owner picks 2.
    let owner = place(t.path(), "250068177", false);
    let r = run(Some(&d), &owner, &json!({"op": "pick", "device": TONY, "n": 2, "words": "2，头发再短一点"}), 30).await;
    assert_eq!(r["card"]["slow"]["hair"]["silhouette"], "short curls", "{r}");

    let sheets = [png(1536, 2048, 7, 300 * 1024), png(3072, 2048, 8, 500 * 1024), png(1536, 2048, 9, 300 * 1024)];
    let r = run(Some(&d), &artist, &json!({"op": "sheets", "device": TONY, "face": data(&sheets[0]), "turn": data(&sheets[1]), "full": data(&sheets[2])}), 40).await;
    assert_eq!((r["card"]["status"].clone(), r["card"]["sheets"]["turn"]["w"].clone()), (json!("picked"), json!(3072)), "{r}");
    let r = run(Some(&d), &artist, &json!({"op": "review", "device": TONY, "pass": true}), 50).await;
    assert_eq!(r["error"], "self_review", "not the painter");
    // Passed after the owner's pick: sealed at once (onboard spec §8.2); sealing it by hand then is too late.
    let r = run(Some(&d), &place(t.path(), XIAOBU, false), &json!({"op": "review", "device": TONY, "pass": true}), 50).await;
    assert_eq!((r["card"]["status"].clone(), r["card"]["history"][0]["change"].clone()), (json!("sealed"), json!("定脸")), "{r}");
    assert_eq!((r["card"]["sealed"]["by"].clone(), r["card"]["sealed"]["via"].clone()), (json!("owner"), json!("pick")), "{r}");
    let r = run(Some(&d), &owner, &json!({"op": "seal", "device": TONY}), 60).await;
    assert_eq!(r["error"], "state", "{r}");

    // Anybody gets the pictures back, checked by their sums.
    let r = run(Some(&d), &place(t.path(), "297283213", false), &json!({"op": "get", "device": TONY}), 70).await;
    assert_eq!((r["ok"].clone(), r["id"].clone(), r["center"].clone()), (json!(true), json!(id), json!(true)), "{r}");
    let got = |k: &str| data_encoding::BASE64.decode(r["files"][k]["data"].as_str().unwrap().as_bytes()).unwrap();
    assert_eq!(got("face"), sheets[0]);
    assert_eq!(got("turn"), sheets[1]);
    assert_eq!(got("c3"), cs[2]);
    assert!(t.path().join(format!("home/host-face/{id}/face.png")).exists(), "kept by the card's number");

    // Sealed: the Host drafting again is refused, nothing changes.
    let before = doc_of(&d).await;
    let r = run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 80).await;
    assert_eq!(r["error"], "sealed");
    assert_eq!(doc_of(&d).await, before);
    let ls = run(Some(&d), &host, &json!({"op": "ls"}), 90).await;
    assert_eq!(ls["cards"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn the_same_card_twice_is_one_card() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let host = place(t.path(), TONY, false);
    let a = run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 10).await;
    let b = run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 20).await;
    assert_eq!((a["ok"].clone(), b["ok"].clone()), (json!(true), json!(true)), "{a} {b}");
    assert_eq!(a["card"]["id"], b["card"]["id"]);
    assert_eq!(doc_of(&d).await["cards"].as_object().unwrap().len(), 1);
}

/// 老庇 is one of the seven the owner settled (`face::SETTLED`): near 小布, taken, and the card says so.
#[tokio::test]
async fn one_of_the_seven_near_xiaobu_is_taken_and_told() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed_xiaobu(&d).await;
    let mut card = three();
    card["color"] = json!("#1F9AA0");
    let r = run(Some(&d), &place(t.path(), "462920235", false), &json!({"op": "draft", "card": card}), 10).await;
    assert_eq!(r["ok"], true, "{r}");
    let said = r["card"]["drafted"]["noted"][0].as_str().unwrap();
    assert!(said.starts_with("东家定过，照收：主色和小布太近"), "{said}");
    assert_eq!(doc_of(&d).await["cards"].as_object().unwrap().len(), 2);
}

#[tokio::test]
async fn a_draft_like_xiaobu_is_refused_and_says_which() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed_xiaobu(&d).await;
    let before = doc_of(&d).await;
    let host = place(t.path(), TONY, false);
    let mut near = three();
    near["color"] = json!("#3A78C0");
    let r = run(Some(&d), &host, &json!({"op": "draft", "card": near}), 10).await;
    assert_eq!(r["error"], "clash", "{r}");
    assert!(r["reasons"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("主色和小布太近")), "{r}");
    let mut hair = three();
    hair["slow"]["hair"]["silhouette"] = json!("Side Part");
    let r = run(Some(&d), &host, &json!({"op": "draft", "card": hair}), 10).await;
    assert!(r["reasons"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("发型和小布一样")), "{r}");
    assert_eq!(doc_of(&d).await, before, "nothing written");
}

#[tokio::test]
async fn with_no_center_show_reads_the_copy_and_draft_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (d, h) = center().await;
    let host = place(t.path(), TONY, true);
    assert_eq!(run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 10).await["ok"], true);
    // The center service goes away.
    h.abort();
    *d.0.lock().unwrap() = None;
    let snap = |p: &Path| std::fs::read(p).unwrap();
    let (cards, mine) = (t.path().join("home/host-face/cards.json"), t.path().join("host/.rapp-host/face/card.json"));
    let (a, b) = (snap(&cards), snap(&mine));
    let r = run(Some(&d), &host, &json!({"op": "show"}), 20).await;
    assert_eq!((r["ok"].clone(), r["center"].clone(), r["card"]["device"].clone()), (json!(true), json!(false), json!(TONY)), "{r}");
    let r = run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 30).await;
    assert_eq!(r["error"], "center_down");
    let r = run(None::<&To>, &host, &json!({"op": "draft", "card": three()}), 30).await;
    assert_eq!(r["error"], "no_center");
    assert_eq!((snap(&cards), snap(&mine)), (a, b), "nothing written here either");
    let r = run(Some(&d), &host, &json!({"op": "candidates", "device": TONY, "files": [data(&png(1, 1, 0, 100))]}), 30).await;
    assert_eq!(r["error"], "center_down");
}

#[tokio::test]
async fn pictures_too_big_or_not_pictures_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let host = place(t.path(), TONY, false);
    run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 10).await;
    let r = run(Some(&d), &host, &json!({"op": "candidates", "device": TONY, "files": [data(b"hello"), data(b"x"), data(b"y")]}), 20).await;
    assert_eq!(r["error"], "not_image");
    let big: Vec<Value> = (0..3).map(|n| data(&png(1536, 2048, n, 1100 * 1024))).collect();
    let r = run(Some(&d), &host, &json!({"op": "candidates", "device": TONY, "files": big}), 20).await;
    assert_eq!(r["error"], "too_big");
    let r = run(Some(&d), &host, &json!({"op": "candidates", "device": TONY, "files": [data(&png(1, 1, 0, 100))]}), 20).await;
    assert_eq!(r["error"], "usage", "three options, three pictures: {r}");
    assert_eq!(doc_of(&d).await["cards"].as_object().unwrap().values().next().unwrap()["status"], "draft");
    assert_eq!(run(Some(&d), &host, &json!({"op": "show", "device": "nobody"}), 20).await["error"], "no card");
}

/// A made-up WAV of `len` bytes: the head, then `fill`.
fn wav(fill: u8, len: usize) -> Vec<u8> {
    let mut b = b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec();
    b.resize(len.max(b.len()), fill);
    b
}

/// The bytes of file `name` in a `get` answer.
fn got(r: &Value, name: &str) -> Option<Vec<u8>> {
    data_encoding::BASE64.decode(r["files"][name]["data"].as_str()?.as_bytes()).ok()
}

/// Round-table data spec 2026-12-31 §3.1: the voice sample is part of the identity. This device's Host stores its own until
/// the card is sealed; from then on only the owner changes it, and the one put aside is still there to be had.
#[tokio::test]
async fn a_voice_is_part_of_the_card() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let host = place(t.path(), TONY, true);
    let artist = place(t.path(), XIAOSAN, false);
    let owner = place(t.path(), "250068177", false);
    assert_eq!(voice(Some(&d), &host, TONY, &data(&wav(1, 400)), false, 5).await["error"], "no card");
    run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 10).await;

    let one = wav(1, 400 * 1024);
    let r = run(Some(&d), &host, &json!({"op": "voice", "file": data(&one)}), 20).await;
    assert_eq!((r["ok"].clone(), r["card"]["voice"]["mime"].clone(), r["card"]["voice"]["size"].clone()), (json!(true), json!("audio/wav"), json!(one.len())), "{r}");
    assert_eq!((r["card"]["voice"]["sha256"].clone(), r["card"]["voice"]["by"].clone(), r["card"]["status"].clone()), (json!(sha_of(&one)), json!(TONY), json!("draft")));
    assert!(r["card"]["voice"]["at"].is_string());
    let id = r["card"]["id"].as_str().unwrap().to_string();
    assert!(t.path().join("host/.rapp-host/face/voice.wav").exists(), "the Host's own copy");

    // Another device's Host may not, whatever it says of itself.
    for cmd in [json!({"op": "voice", "device": TONY, "file": data(&wav(9, 400))}), json!({"op": "voice", "device": TONY, "file": data(&wav(9, 400)), "owner": true, "by": "owner"})] {
        let r = run(Some(&d), &artist, &cmd, 21).await;
        assert_eq!((r["error"].clone(), r["of"].clone()), (json!("owner only"), json!("voice")), "{r}");
    }

    // Drafting again, the candidates, the pick and the sheets leave it where it is.
    run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 22).await;
    let cs: Vec<Value> = (1..=3).map(|n| data(&png(64, 64, n, 2000))).collect();
    assert_eq!(run(Some(&d), &artist, &json!({"op": "candidates", "device": TONY, "files": cs}), 30).await["ok"], true);
    run(Some(&d), &owner, &json!({"op": "pick", "device": TONY, "n": 1}), 31).await;
    let sheets = [png(64, 64, 7, 3000), png(64, 64, 8, 3000), png(64, 64, 9, 3000)];
    run(Some(&d), &artist, &json!({"op": "sheets", "device": TONY, "face": data(&sheets[0]), "turn": data(&sheets[1]), "full": data(&sheets[2])}), 32).await;
    // Passed, a picked card is sealed at once (host-onboard spec §8).
    let r = run(Some(&d), &place(t.path(), XIAOBU, false), &json!({"op": "review", "device": TONY, "pass": true}), 33).await;
    assert_eq!((r["card"]["status"].clone(), r["card"]["voice"]["sha256"].clone()), (json!("sealed"), json!(sha_of(&one))), "{r}");
    let other = place(t.path(), "297283213", false);
    let r = run(Some(&d), &other, &json!({"op": "get", "device": TONY}), 35).await;
    assert_eq!((got(&r, "voice"), got(&r, "face")), (Some(one.clone()), Some(sheets[0].clone())));

    // Sealed: not the Host's to change any more, and nothing is written.
    let before = doc_of(&d).await;
    let two = [b"ID3\x04".to_vec(), vec![2; 300 * 1024]].concat();
    assert_eq!(run(Some(&d), &host, &json!({"op": "voice", "file": data(&two)}), 40).await["error"], "owner only");
    assert_eq!(doc_of(&d).await, before);
    // The owner may; the sheets stay, the one before is kept, and the history says so.
    let r = voice(Some(&d), &host, TONY, &data(&two), true, 41).await;
    assert_eq!((r["card"]["voice"]["mime"].clone(), r["card"]["voice"]["by"].clone(), r["card"]["status"].clone()), (json!("audio/mpeg"), json!("owner"), json!("sealed")), "{r}");
    assert_eq!((r["card"]["history"][1]["change"].clone(), r["card"]["history"][1]["voice"].clone()), (json!("换声音"), json!(sha_of(&one))), "{r}");
    assert_eq!(r["card"]["sheets"], before["cards"][&id]["sheets"]);
    let r = run(Some(&d), &other, &json!({"op": "get", "device": TONY}), 42).await;
    assert_eq!((got(&r, "voice"), got(&r, "voice-old")), (Some(two.clone()), Some(one.clone())));
    for (n, name) in ["face", "turn", "full"].iter().enumerate() {
        assert_eq!(got(&r, name).as_ref(), Some(&sheets[n]), "{name}");
    }
    let kept = t.path().join(format!("home/host-face/{id}"));
    assert!(kept.join("voice.mp3").exists() && !kept.join("voice.wav").exists() && kept.join("voice-old.wav").exists(), "one copy of each");
    assert!(!t.path().join("host/.rapp-host/face/voice.wav").exists());

    // A third: the first is gone from the center service, the second is the one kept.
    let three = wav(3, 1000);
    assert_eq!(voice(Some(&d), &owner, TONY, &data(&three), true, 50).await["ok"], true);
    let mut c = open(&d).await.unwrap();
    assert_eq!(get_with(&mut c, &chunk_doc(&sha_of(&one), 0)).await.unwrap().1, Value::Null);
    let r = run(Some(&d), &other, &json!({"op": "get", "device": TONY}), 51).await;
    assert_eq!((got(&r, "voice"), got(&r, "voice-old")), (Some(three), Some(two)));
}

/// Two Hosts given the same sample share its pieces: one changing its own leaves the other's whole.
#[tokio::test]
async fn a_shared_voice_stays_for_the_other() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed_xiaobu(&d).await;
    let host = place(t.path(), TONY, false);
    run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 10).await;
    let same = wav(1, 200 * 1024);
    for dev in [TONY, XIAOBU] {
        assert_eq!(voice(Some(&d), &host, dev, &data(&same), true, 20).await["ok"], true);
    }
    for n in 2..=3 {
        assert_eq!(voice(Some(&d), &host, TONY, &data(&wav(n, 500)), true, 20 + u64::from(n)).await["ok"], true);
    }
    let r = run(Some(&d), &host, &json!({"op": "get", "device": XIAOBU}), 30).await;
    assert_eq!(got(&r, "voice"), Some(same));
}

#[tokio::test]
async fn a_voice_too_big_or_not_sound_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let host = place(t.path(), TONY, false);
    run(Some(&d), &host, &json!({"op": "draft", "card": three()}), 10).await;
    let before = doc_of(&d).await;
    let put = |b: Vec<u8>| json!({"op": "voice", "file": data(&b)});
    let r = run(Some(&d), &host, &put(wav(1, (1 << 20) + 1)), 20).await;
    assert_eq!((r["error"].clone(), r["max"].clone(), r["of"].clone()), (json!("too_big"), json!(1 << 20), json!("voice")), "{r}");
    assert_eq!(run(Some(&d), &host, &put(png(1, 1, 0, 100)), 20).await["error"], "not_audio");
    assert_eq!(run(Some(&d), &host, &json!({"op": "voice"}), 20).await["error"], "usage");
    assert_eq!(run(None::<&To>, &host, &put(wav(1, 100)), 20).await["error"], "no_center");
    // With the pictures, 3 MB: a voice that does not fit beside them is refused, and so are pictures beside a voice.
    let cs: Vec<Value> = (1..=3).map(|n| data(&png(64, 64, n, 800 * 1024))).collect();
    assert_eq!(run(Some(&d), &host, &json!({"op": "candidates", "files": cs}), 30).await["ok"], true);
    assert_eq!(run(Some(&d), &host, &put(wav(1, 900 * 1024)), 40).await["error"], "too_big");
    assert_eq!(run(Some(&d), &host, &put(wav(1, 1 << 19)), 41).await["ok"], true);
    let cs: Vec<Value> = (4..=6).map(|n| data(&png(64, 64, n, 900 * 1024))).collect();
    assert_eq!(run(Some(&d), &host, &json!({"op": "candidates", "files": cs}), 42).await["error"], "too_big");
    assert_ne!(doc_of(&d).await, before);
}

#[test]
fn picking_and_sealing_are_the_owners() {
    assert!(crate::ipc::OWNER_ONLY.contains(&"host_face_voice"));
    assert!(crate::ipc::OWNER_ONLY.contains(&"host_face_pick"));
    assert!(crate::ipc::OWNER_ONLY.contains(&"host_face_seal"));
    assert!(!crate::ipc::OWNER_ONLY.contains(&"host_face"), "anybody may read and draft");
    assert_eq!(chunk_doc(&"a".repeat(64), 12).len(), 23);
    assert!(rapp_center::prefs::is_doc_name(&files_doc("hf-abcdefgh")), "a document name the center service takes");
    assert!(rapp_center::prefs::is_doc_name(&chunk_doc(&"0123456789abcdef".repeat(4), 17)));
}

/// A way to the center service through a relay that keeps what was asked (the request lines).
#[derive(Clone)]
struct Seen {
    to: SocketAddr,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Dial for Seen {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (near, far) = tokio::io::duplex(1 << 20);
        let up = TcpStream::connect(self.to).await.map_err(|_| DialErr::Down("refused"))?;
        let asked = self.asked.clone();
        tokio::spawn(async move {
            let (mut nr, mut nw) = tokio::io::split(far);
            let (mut ur, mut uw) = up.into_split();
            let out = async {
                let mut buf = vec![0u8; 64 << 10];
                while let Ok(n) = nr.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    for l in String::from_utf8_lossy(&buf[..n]).lines().filter(|l| l.starts_with("GET ") || l.starts_with("PUT ")) {
                        asked.lock().unwrap().push(l.to_string());
                    }
                    if uw.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            };
            let back = async {
                let _ = tokio::io::copy(&mut ur, &mut nw).await;
            };
            tokio::join!(out, back);
        });
        Ok(Box::new(near))
    }
}

/// 森·太一 12-30: `all` leaves the pieces out on a new center service; an older one still has them there. rApp reads
/// the cards, the lists and the pieces by name only, never `all` nor the watch: it works the same with either, and an
/// app that syncs its settings from an older one only pulls more.
#[tokio::test]
async fn pictures_are_read_by_name_never_with_all() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let to = d.0.lock().unwrap().unwrap();
    let seen = Seen { to, asked: Arc::default() };
    let host = place(t.path(), TONY, false);
    assert_eq!(run(Some(&seen), &host, &json!({"op": "draft", "card": three()}), 10).await["ok"], true);
    let cs: Vec<Value> = (1..=3).map(|n| data(&png(64, 64, n, 300 * 1024))).collect();
    let artist = place(t.path(), XIAOSAN, false);
    assert_eq!(run(Some(&seen), &artist, &json!({"op": "candidates", "device": TONY, "files": cs}), 20).await["ok"], true);
    let r = run(Some(&seen), &place(t.path(), "297283213", false), &json!({"op": "get", "device": TONY}), 30).await;
    assert_eq!(r["files"].as_object().unwrap().len(), 3, "{r}");
    run(Some(&seen), &host, &json!({"op": "ls"}), 40).await;
    let asked = seen.asked.lock().unwrap().clone();
    assert!(asked.iter().any(|l| l.contains("/prefs/v1/hfb-")), "{asked:?}");
    assert!(!asked.iter().any(|l| l.contains("/prefs/v1/all") || l.contains("/v1/watch")), "{asked:?}");
    // On this (new) center the pieces are not in `all`; the cards and lists are.
    let mut c = open(&d).await.unwrap();
    let (status, body) = c.get("/prefs/v1/all", 8 << 20).await.unwrap();
    let all: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status, 200);
    assert!(all.as_object().unwrap().keys().all(|k| !k.starts_with("hfb-")), "{}", all.as_object().unwrap().keys().cloned().collect::<Vec<_>>().join(","));
    assert!(all.get("host-face").is_some() && all.as_object().unwrap().keys().any(|k| k.starts_with("host-face-hf-")));
}
