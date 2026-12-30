//! The pieces against a real center service on 127.0.0.1.

use super::*;
use crate::host::center_test::{center, webp};

const SCOPE: &str = "abcd2345";

fn blob(name: &str, fill: u8, len: usize) -> Blob {
    Blob { name: name.into(), mime: "image/webp", bytes: webp(fill, len) }
}

#[tokio::test]
async fn a_picture_comes_back_whole() {
    let (d, _h) = center().await;
    let mut c = open(&d).await.unwrap();
    let b = blob("idle.webp", 7, 400 * 1024);
    let f = entry(&b);
    assert_eq!((f["parts"].clone(), f["size"].clone(), f["mime"].clone()), (json!(3), json!(400 * 1024), json!("image/webp")));
    put(&mut c, SCOPE, std::slice::from_ref(&b), 10).await.unwrap();
    assert_eq!(get(&mut c, SCOPE, &f).await.unwrap(), b.bytes);
    let at = get_with(&mut c, &piece(SCOPE, f["sha256"].as_str().unwrap(), 0)).await.unwrap().0;
    put(&mut c, SCOPE, &[b], 99_000).await.unwrap();
    assert_eq!(get_with(&mut c, &piece(SCOPE, f["sha256"].as_str().unwrap(), 0)).await.unwrap().0, at, "the same again is not written again");
}

#[tokio::test]
async fn a_missing_piece_is_broken() {
    let (d, _h) = center().await;
    let mut c = open(&d).await.unwrap();
    let b = blob("idle.webp", 7, 400 * 1024);
    let f = entry(&b);
    assert_eq!(get(&mut c, SCOPE, &f).await, Err("broken"), "none there");
    put(&mut c, SCOPE, &[b], 10).await.unwrap();
    let name = piece(SCOPE, f["sha256"].as_str().unwrap(), 1);
    try_edit_with(&mut c, &name, 20, &|_| Ok::<_, ()>(Value::Null)).await.unwrap().unwrap();
    assert_eq!(get(&mut c, SCOPE, &f).await, Err("broken"));
    for bad in [json!(null), json!({"sha256": "短", "parts": 1}), json!({"sha256": "ab", "parts": 1}), json!({"sha256": "0".repeat(64), "parts": 100_000})] {
        assert_eq!(get(&mut c, SCOPE, &bad).await, Err("broken"), "{bad}");
    }
}

#[tokio::test]
async fn clear_keeps_what_the_list_still_has() {
    let (d, _h) = center().await;
    let mut c = open(&d).await.unwrap();
    let (a, b) = (blob("idle.webp", 1, 200 * 1024), blob("work.webp", 2, 200 * 1024));
    let (fa, fb) = (entry(&a), entry(&b));
    put(&mut c, SCOPE, &[a, b], 10).await.unwrap();
    // Another file of the list is the same picture as `a`, however deep in it.
    let list = json!({"outfits": {"x": {"files": {"wait.webp": fa}}}});
    try_edit_with(&mut c, "host-wear-hf-abcd2345", 15, &|_| Ok::<_, ()>(list.clone())).await.unwrap().unwrap();
    clear(&mut c, SCOPE, &[fa.clone(), fb.clone()], Some("host-wear-hf-abcd2345"), 20).await;
    assert!(get(&mut c, SCOPE, &fa).await.is_ok());
    assert_eq!(get(&mut c, SCOPE, &fb).await, Err("broken"));
    for k in 0..2 {
        assert_eq!(get_with(&mut c, &piece(SCOPE, fb["sha256"].as_str().unwrap(), k)).await.unwrap().1, Value::Null);
    }
}

#[test]
fn the_longest_name_fits() {
    let n = piece(scope_of("hf-abcd2345"), &"f".repeat(64), 99);
    assert_eq!(n, format!("hfb-abcd2345-{}-99", "f".repeat(16)));
    assert!(n.len() <= 32, "{}", n.len());
}

#[test]
fn only_webp_by_its_bytes() {
    let b64 = |b: &[u8]| data_encoding::BASE64.encode(b);
    let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0];
    let r = blobs_of(&json!({"idle.webp": b64(&webp(1, 40)), "tint/idle.webp": b64(&webp(2, 40))})).unwrap();
    assert_eq!(r.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["idle.webp", "tint/idle.webp"]);
    assert_eq!(blobs_of(&json!({"idle.webp": b64(&png)})).err().unwrap(), json!({"ok": false, "error": "not_webp", "file": "idle.webp"}));
    for bad in [json!(null), json!({}), json!({"idle.webp": "不是 base64"}), json!({"idle.webp": 1})] {
        assert_eq!(blobs_of(&bad).err().unwrap()["error"], "usage", "{bad}");
    }
}

#[test]
fn a_name_that_leaves_the_folder_is_refused() {
    let b = data_encoding::BASE64.encode(&webp(1, 40));
    for bad in ["../x.webp", "/x.webp", "a/../x.webp", "a\\x.webp", "", ".webp", "a//x.webp", "a/b/x.webp", "x.png", "C:x.webp"] {
        assert_eq!(blobs_of(&json!({bad: b})).err().unwrap(), json!({"ok": false, "error": "bad_name", "file": bad}));
    }
}
