//! The cards against a real center service on 127.0.0.1 (host-face spec §9 F1's checks), and with none reached.

use super::*;
use crate::outbox::DialErr;
use std::net::SocketAddr;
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

const TONY: &str = "591813612";
const XIAOSAN: &str = "785642303";
const XIAOBU: &str = "183996212";

fn place(t: &Path, me: &str, host: bool) -> Place {
    Place { home: t.join("home"), me: me.into(), host_dir: host.then(|| t.join("host")) }
}

/// A made-up PNG of \`len\` bytes: the signature and an IHDR of \`w\` × \`h\`, then \`fill\`.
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
    let r = run(Some(&d), &place(t.path(), XIAOBU, false), &json!({"op": "review", "device": TONY, "pass": true}), 50).await;
    assert_eq!(r["card"]["status"], "sheets", "{r}");
    let r = run(Some(&d), &owner, &json!({"op": "seal", "device": TONY}), 60).await;
    assert_eq!((r["card"]["status"].clone(), r["card"]["history"][0]["change"].clone()), (json!("sealed"), json!("定脸")), "{r}");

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

#[test]
fn picking_and_sealing_are_the_owners() {
    assert!(crate::ipc::OWNER_ONLY.contains(&"host_face_pick"));
    assert!(crate::ipc::OWNER_ONLY.contains(&"host_face_seal"));
    assert!(!crate::ipc::OWNER_ONLY.contains(&"host_face"), "anybody may read and draft");
    assert_eq!(chunk_doc(&"a".repeat(64), 12).len(), 23);
    assert!(rapp_center::prefs::is_doc_name(&files_doc("hf-abcdefgh")), "a document name the center service takes");
    assert!(rapp_center::prefs::is_doc_name(&chunk_doc(&"0123456789abcdef".repeat(4), 17)));
}
