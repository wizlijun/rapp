//! Wardrobes against a real center service on 127.0.0.1, with a line that breaks, and with none reached.

use super::*;
use crate::center_doc::open;
use crate::host::center_test::{center, webp, Cut, To};
use std::path::Path;
use std::sync::atomic::AtomicUsize;

const TONY: &str = "591813612";
const OTHER: &str = "785642303";
const CARD: &str = "hf-abcd2345";

fn place(t: &Path, me: &str) -> Place {
    Place { home: t.join(me), me: me.into(), host_dir: None }
}

/// `h` hours after 2026-12-31 09:00 in Tokyo.
fn at(h: i64) -> Now {
    Now { utc: "2026-12-31T00:00:00Z".parse::<chrono::DateTime<chrono::Utc>>().unwrap() + chrono::Duration::hours(h), offset: chrono::FixedOffset::east_opt(9 * 3600).unwrap() }
}

/// Tony's card, on `device`, put straight in.
async fn seed(d: &To, device: &str) {
    let mut c = open(d).await.unwrap();
    let doc = json!({"v": 1, "cards": {CARD: {"v": 1, "id": CARD, "device": device, "status": "sealed", "names": [{"name": "托尼 A"}]}}});
    try_edit_with(&mut c, "host-face", 1, &|_| Ok::<_, ()>(doc.clone())).await.unwrap().unwrap();
}

fn b64(b: &[u8]) -> Value {
    json!(data_encoding::BASE64.encode(b))
}

/// An outfit's command: four pictures of `len` bytes, no two alike, and a mask.
fn outfit(kind: &str, fill: u8, len: usize) -> Value {
    let mut files = Map::new();
    for (n, s) in STATES.iter().enumerate() {
        files.insert(format!("{s}.webp"), b64(&webp(fill + n as u8, len)));
    }
    files.insert("tint/idle.webp".into(), b64(&webp(fill, 900)));
    json!({"op": "add", "manifest": {"v": 1, "kind": "stills", "name": "托尼 A", "outfit": {"level": 3, "kind": kind}, "source": {"made_at": "2026-12-30"}}, "files": files})
}

fn with(mut v: Value, k: &str, x: Value) -> Value {
    v[k] = x;
    v
}

async fn doc_of(d: &To, name: &str) -> Value {
    get_with(&mut open(d).await.unwrap(), name).await.unwrap().1
}

/// The pieces of `f` there are in the center service.
async fn pieces_there(d: &To, f: &Value) -> usize {
    let mut n = 0;
    for k in 0..f["parts"].as_u64().unwrap() {
        n += usize::from(!doc_of(d, &format!("hfb-abcd2345-{}-{k}", &f["sha256"].as_str().unwrap()[..16])).await.is_null());
    }
    n
}

#[tokio::test]
async fn an_outfit_goes_in_and_comes_back() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let tony = place(t.path(), TONY);
    let cmd = with(outfit("dev", 1, 300 * 1024), "wear", json!(true));
    let r = run(Some(&d), &tony, &cmd, false, &at(0)).await;
    assert_eq!((r["ok"].clone(), r["name"].clone(), r["id"].clone()), (json!(true), json!("l3-dev"), json!(CARD)), "{r}");
    let of = r["outfit"].clone();
    assert_eq!(r["worn"], json!({"outfit": of, "since": "2026-12-31T00:00:00Z", "by": "host"}));
    // Another device, which has nothing kept, reads it.
    let other = place(t.path(), OTHER);
    let r = run(Some(&d), &other, &json!({"op": "get", "device": TONY}), false, &at(1)).await;
    assert_eq!((r["ok"].clone(), r["outfit"].clone(), r["center"].clone()), (json!(true), of.clone(), json!(true)), "{r}");
    assert_eq!(r["manifest"], cmd["manifest"]);
    assert_eq!(r["files"].as_object().unwrap().len(), 5);
    for (n, f) in r["files"].as_object().unwrap() {
        assert_eq!(f["data"], cmd["files"][n], "{n}");
    }
    // The Host moved to another device: its wardrobe went with its card.
    seed(&d, "100200300").await;
    let r = run(Some(&d), &other, &json!({"op": "get", "device": "100200300"}), false, &at(1)).await;
    assert_eq!(r["outfit"], of);
}

#[tokio::test]
async fn only_its_own_and_the_owner_any() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let other = place(t.path(), OTHER);
    for op in ["add", "wear", "back", "hold", "off", "rm"] {
        let cmd = with(with(with(outfit("dev", 1, 2000), "op", json!(op)), "device", json!(TONY)), "by", json!("owner"));
        assert_eq!(run(Some(&d), &other, &cmd, false, &at(0)).await["error"], crate::ipc::OWNER_REFUSED, "{op}");
    }
    assert_eq!(doc_of(&d, "host-wear-hf-abcd2345").await, Value::Null);
    let r = run(Some(&d), &other, &with(outfit("dev", 1, 2000), "device", json!(TONY)), true, &at(0)).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(crate::ipc::OWNER_ONLY.contains(&"host_wear_any") && !crate::ipc::OWNER_ONLY.contains(&"host_wear"));
    let r = run(Some(&d), &other, &outfit("dev", 1, 2000), false, &at(0)).await;
    assert_eq!((r["error"].clone(), r["device"].clone()), (json!("no card"), json!(OTHER)), "no card, no wardrobe");
}

#[tokio::test]
async fn too_big_and_badly_made_leave_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let tony = place(t.path(), TONY);
    let big = outfit("dev", 1, 600 * 1024);
    let r = run(Some(&d), &tony, &big, false, &at(0)).await;
    assert_eq!((r["error"].clone(), r["max"].clone()), (json!("too_big"), json!(2 << 20)), "{r}");
    let mut short = outfit("dev", 1, 2000);
    short["files"].as_object_mut().unwrap().remove("wait.webp");
    assert_eq!(run(Some(&d), &tony, &short, false, &at(0)).await, json!({"ok": false, "error": "missing", "file": "wait.webp"}));
    let mut more = outfit("dev", 1, 2000);
    more["files"]["face.webp"] = b64(&webp(1, 20));
    assert_eq!(run(Some(&d), &tony, &more, false, &at(0)).await, json!({"ok": false, "error": "bad_name", "file": "face.webp"}));
    for kind in [json!("../x"), json!(""), json!(3)] {
        let mut bad = outfit("dev", 1, 2000);
        bad["manifest"]["outfit"]["kind"] = kind;
        assert_eq!(run(Some(&d), &tony, &bad, false, &at(0)).await["error"], "usage");
    }
    for bad in [json!({"op": "fly"}), json!({"op": "wear"}), json!({"op": "hold"}), json!({"op": "off", "by": "cat"})] {
        assert_eq!(run(Some(&d), &tony, &bad, false, &at(0)).await["error"], "usage", "{bad}");
    }
    assert_eq!(doc_of(&d, "host-wear-hf-abcd2345").await, Value::Null);
    let f = pics::entry(&pics::blobs_of(&json!({"idle.webp": big["files"]["idle.webp"]})).unwrap()[0]);
    assert_eq!(pieces_there(&d, &f).await, 0);
}

#[tokio::test]
async fn a_send_that_breaks_off_changes_nothing_and_goes_through_again() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let tony = place(t.path(), TONY);
    run(Some(&d), &tony, &with(with(outfit("dev", 1, 2000), "wear", json!(true)), "by", json!("owner")), false, &at(0)).await;
    let before = doc_of(&d, "host-wear-hf-abcd2345").await;
    let next = with(outfit("ops", 50, 400 * 1024), "wear", json!(true));
    let cut = Cut { to: d.0.lock().unwrap().unwrap(), left: Arc::new(AtomicUsize::new(900 * 1024)) };
    let r = run(Some(&cut), &tony, &next, false, &at(1)).await;
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(doc_of(&d, "host-wear-hf-abcd2345").await, before, "worn as before");
    let r = run(Some(&d), &tony, &next, false, &at(1)).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = run(Some(&d), &place(t.path(), OTHER), &json!({"op": "get", "device": TONY}), false, &at(1)).await;
    assert_eq!(r["files"]["idle.webp"]["data"], next["files"]["idle.webp"]);
}

#[tokio::test]
async fn held_back_it_is_kept_and_not_worn() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let tony = place(t.path(), TONY);
    assert_eq!(run(Some(&d), &tony, &json!({"op": "hold", "on": true, "by": "owner"}), false, &at(0)).await["hold"], true);
    let r = run(Some(&d), &tony, &with(outfit("dev", 1, 2000), "wear", json!(true)), false, &at(0)).await;
    assert_eq!((r["error"].clone(), r["reason"].clone(), r["kept"].clone()), (json!("refused"), json!("hold"), json!(true)), "{r}");
    let ls = run(Some(&d), &tony, &json!({"op": "ls"}), false, &at(0)).await;
    assert_eq!((ls["wardrobe"]["worn"].clone(), ls["wardrobe"]["outfits"].as_object().unwrap().len()), (Value::Null, 1));
    let get = run(Some(&d), &tony, &json!({"op": "get"}), false, &at(0)).await;
    assert_eq!((get["ok"].clone(), get["outfit"].clone()), (json!(true), Value::Null), "nothing worn: the recruit");
    // The owner names it all the same; then back has nothing before it.
    let r = run(Some(&d), &tony, &json!({"op": "wear", "outfit": "l3-dev", "by": "owner"}), false, &at(1)).await;
    assert_eq!(r["worn"]["by"], "owner", "{r}");
    assert_eq!(run(Some(&d), &tony, &json!({"op": "back"}), false, &at(2)).await["reason"], "nothing-before");
    let r = run(Some(&d), &tony, &json!({"op": "off", "by": "owner"}), false, &at(3)).await;
    assert_eq!((r["ok"].clone(), r["outfit"].clone()), (json!(true), Value::Null));
}

#[tokio::test]
async fn with_no_center_the_copy_is_read_and_nothing_written() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let tony = place(t.path(), TONY);
    let cmd = with(outfit("dev", 1, 300 * 1024), "wear", json!(true));
    run(Some(&d), &tony, &cmd, false, &at(0)).await;
    let there = d.0.lock().unwrap().take();
    let ls = run(Some(&d), &tony, &json!({"op": "ls"}), false, &at(1)).await;
    assert_eq!((ls["ok"].clone(), ls["center"].clone(), ls["wardrobe"]["worn"]["by"].clone()), (json!(true), json!(false), json!("host")), "{ls}");
    let r = run(Some(&d), &tony, &json!({"op": "get"}), false, &at(1)).await;
    assert_eq!((r["center"].clone(), r["files"]["wait.webp"]["data"].clone()), (json!(false), cmd["files"]["wait.webp"].clone()));
    assert_eq!(run(Some(&d), &tony, &json!({"op": "off", "by": "owner"}), false, &at(1)).await["error"], "center_down");
    assert_eq!(run(None::<&To>, &tony, &outfit("ops", 9, 2000), false, &at(1)).await["error"], "no_center");
    // A copy that is not what the wardrobe says is not shown.
    let sha = ls["wardrobe"]["outfits"].as_object().unwrap().values().next().unwrap()["files"]["idle.webp"]["sha256"].as_str().unwrap().to_string();
    std::fs::write(tony.home.join(format!("rt/files/{sha}.webp")), b"half").unwrap();
    assert_eq!(run(Some(&d), &tony, &json!({"op": "get"}), false, &at(1)).await["error"], "center_down");
    *d.0.lock().unwrap() = there;
    assert_eq!(run(Some(&d), &tony, &json!({"op": "get"}), false, &at(1)).await["files"]["idle.webp"]["data"], cmd["files"]["idle.webp"]);
}

#[tokio::test]
async fn what_is_taken_out_leaves_room_and_shared_pictures() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let tony = place(t.path(), TONY);
    let a = outfit("dev", 1, 200 * 1024);
    let mut b = outfit("ops", 50, 200 * 1024);
    b["files"]["wait.webp"] = a["files"]["wait.webp"].clone();
    run(Some(&d), &tony, &with(a, "wear", json!(true)), false, &at(0)).await;
    run(Some(&d), &tony, &b, false, &at(0)).await;
    let doc = doc_of(&d, "host-wear-hf-abcd2345").await;
    let ops = doc["outfits"].as_object().unwrap().values().find(|o| o["kind"] == "ops").unwrap()["files"].clone();
    assert_eq!(pieces_there(&d, &ops["idle.webp"]).await, 2);
    assert_eq!(run(Some(&d), &tony, &json!({"op": "rm", "outfit": "l3-dev"}), false, &at(0)).await["reason"], "worn");
    assert_eq!(run(Some(&d), &tony, &json!({"op": "rm", "outfit": "l3-ops"}), false, &at(0)).await["ok"], true);
    assert_eq!(pieces_there(&d, &ops["idle.webp"]).await, 0);
    assert_eq!(pieces_there(&d, &ops["wait.webp"]).await, 2, "the other outfit has it too");
    assert_eq!(run(Some(&d), &tony, &json!({"op": "get"}), false, &at(0)).await["ok"], true);
}

#[tokio::test]
async fn two_computers_move_their_wardrobes_in() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let tony = place(t.path(), TONY);
    // Both kept a `legacy` drawn the same day, other pictures; the second one put its own on later.
    let moved = |fill: u8| {
        let mut o = with(with(outfit("dev", fill, 2000), "moved", json!(true)), "by", json!("owner"));
        o["manifest"]["outfit"] = Value::Null;
        o
    };
    let on = |of: &Value, since: &str| json!({"op": "wear", "outfit": of, "since": since, "moved": true, "by": "owner"});
    let first = run(Some(&d), &tony, &moved(1), false, &at(0)).await["outfit"].clone();
    let r = run(Some(&d), &tony, &on(&first, "2026-12-29T00:10:00Z"), false, &at(0)).await;
    assert_eq!(r["worn"], json!({"outfit": first, "since": "2026-12-29T00:10:00Z", "by": "owner"}), "{r}");
    let second = run(Some(&d), &tony, &moved(60), false, &at(1)).await["outfit"].clone();
    assert_ne!(first, second);
    assert_eq!(doc_of(&d, "host-wear-hf-abcd2345").await["worn"]["outfit"], first, "putting it in changes nothing worn");
    let r = run(Some(&d), &tony, &on(&second, "2026-12-29T10:48:23Z"), false, &at(1)).await;
    assert_eq!(r["outfit"], second, "{r}");
    // The first computer again: nothing twice, and what is worn stays.
    assert_eq!(run(Some(&d), &tony, &moved(1), false, &at(2)).await["outfit"], first);
    assert_eq!(run(Some(&d), &tony, &on(&first, "2026-12-29T00:10:00Z"), false, &at(2)).await["outfit"], second);
    assert_eq!(doc_of(&d, "host-wear-hf-abcd2345").await["outfits"].as_object().unwrap().len(), 2);
    // Not the Host's own doing.
    assert_eq!(run(Some(&d), &tony, &with(moved(9), "by", json!("host")), false, &at(2)).await["error"], "usage");
}

#[tokio::test]
async fn with_the_owners_token_it_is_the_owner() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let other = place(t.path(), OTHER);
    let r = run(Some(&d), &other, &with(with(outfit("dev", 1, 2000), "wear", json!(true)), "device", json!(TONY)), true, &at(0)).await;
    assert_eq!(r["worn"]["by"], "owner", "{r}");
    // A Host that says it is its own doing is held to its rules, token or not.
    run(Some(&d), &other, &json!({"op": "hold", "on": true, "device": TONY}), true, &at(0)).await;
    let r = run(Some(&d), &other, &json!({"op": "off", "device": TONY, "by": "host"}), true, &at(0)).await;
    assert_eq!((r["error"].as_str(), r["reason"].as_str()), (Some("refused"), Some("hold")), "{r}");
}

/// One device takes an outfit out while another puts one in with the same pictures: whichever is first, what the wardrobe
/// names is there.
#[tokio::test]
async fn taken_out_here_and_put_in_there_at_once() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    seed(&d, TONY).await;
    let (tony, other) = (place(t.path(), TONY), place(t.path(), OTHER));
    for n in 0..12 {
        let r = run(Some(&d), &tony, &outfit("dev", 1, 200 * 1024), false, &at(n)).await;
        assert_eq!(r["ok"], true, "{r}");
        let (out, put) = (with(json!({"op": "rm", "outfit": "l3-dev"}), "device", json!(TONY)), with(outfit("ops", 1, 200 * 1024), "device", json!(TONY)));
        let late = std::time::Duration::from_millis(n as u64 * 2);
        let (now, later) = (at(n), at(n));
        let (a, b) = tokio::join!(run(Some(&d), &tony, &out, false, &now), async {
            tokio::time::sleep(late).await;
            run(Some(&d), &other, &put, true, &later).await
        });
        assert_eq!((a["ok"].clone(), b["ok"].clone()), (json!(true), json!(true)), "{a} {b}");
        let ops = doc_of(&d, "host-wear-hf-abcd2345").await["outfits"][b["outfit"].as_str().unwrap()]["files"].clone();
        for (name, f) in ops.as_object().unwrap() {
            assert_eq!(pieces_there(&d, f).await as u64, f["parts"].as_u64().unwrap(), "round {n}, {name}");
        }
        run(Some(&d), &tony, &json!({"op": "rm", "outfit": "l3-ops"}), false, &at(n)).await;
    }
}
