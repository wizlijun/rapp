//! rust/relay/api/samples/vectors.json: the Rust side of the three implementations (spec §10.4).
//! The user id and the activation code's derivations live outside the relay (U7), so they are
//! computed here with ring directly; the relay's own part is `open_box` and `proof`.

use data_encoding::HEXLOWER;
use rapp_relay::activate::{open_box, proof};
use rapp_wire::{join_hash, Key};
use ring::hkdf::{Salt, HKDF_SHA256};
use ring::hmac;
use serde_json::Value;

fn vectors() -> Value {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/api/samples/vectors.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn unhex(v: &Value) -> Vec<u8> {
    HEXLOWER.decode(v.as_str().unwrap().as_bytes()).unwrap()
}

struct Len32;
impl ring::hkdf::KeyType for Len32 {
    fn len(&self) -> usize {
        32
    }
}

fn hkdf(ikm: &[u8], label: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    let label = [label.as_bytes()];
    Salt::new(HKDF_SHA256, &[]).extract(ikm).expand(&label, Len32).unwrap().fill(&mut out).unwrap();
    out
}

#[test]
fn user_ids() {
    let v = vectors();
    let all = v["user_id"].as_array().unwrap();
    assert!(all.len() >= 6);
    for t in all {
        let norm = t["email"].as_str().unwrap().trim().to_lowercase();
        assert_eq!(norm, t["normalized"].as_str().unwrap());
        let key = hmac::Key::new(hmac::HMAC_SHA256, &unhex(&t["relay_fp"]));
        let mut msg = b"rapp user/1\0".to_vec();
        msg.extend_from_slice(norm.as_bytes());
        assert_eq!(HEXLOWER.encode(hmac::sign(&key, &msg).as_ref()), t["user_id"].as_str().unwrap());
    }
}

#[test]
fn activation_codes() {
    let v = vectors();
    for t in v["activation"].as_array().unwrap() {
        let code = unhex(&t["code"]);
        let b32 = data_encoding::BASE32_NOPAD.encode(&code).to_ascii_lowercase();
        assert_eq!(b32, t["code_b32"].as_str().unwrap());
        assert_eq!(b32.len(), 52);
        assert_eq!(HEXLOWER.encode(&hkdf(&code, "rapp activate id/1")), t["id"].as_str().unwrap());
        assert_eq!(HEXLOWER.encode(&hkdf(&code, "rapp activate seal/1")), t["seal"].as_str().unwrap());
    }
}

#[test]
fn keys_and_key_hashes() {
    let v = vectors();
    for t in v["key"].as_array().unwrap() {
        let root: [u8; 16] = unhex(&t["root"]).try_into().unwrap();
        let relay = t["fp16"].as_str().map(|_| unhex(&t["fp16"]).try_into().unwrap());
        let k = Key { relay, root };
        assert_eq!(join_hash(&k.join()), t["key_hash"].as_str().unwrap());
        if let Some(text) = t["key"].as_str() {
            assert_eq!(k.to_string(), text);
            assert_eq!(text.parse::<Key>().unwrap().root, root);
            assert_eq!(&text[4..30], t["fp16_b32"].as_str().unwrap());
        }
    }
}

#[test]
fn boxes_open_and_proofs_match() {
    let v = vectors();
    for t in v["box"].as_array().unwrap() {
        let seal: [u8; 32] = unhex(&t["seal"]).try_into().unwrap();
        let id = t["id"].as_str().unwrap();
        let b = t["box"].as_str().unwrap();
        assert_eq!(open_box(&seal, id, b).unwrap().to_vec(), unhex(&t["key_hash"]));
        assert_eq!(&HEXLOWER.encode(&data_encoding::BASE64URL_NOPAD.decode(b.as_bytes()).unwrap()[..12]), t["nonce"].as_str().unwrap());
        assert_eq!(proof(&seal, id), t["proof"].as_str().unwrap());
        // Any other id, seal or byte: nothing.
        let other_id = format!("{}{}", if id.starts_with('a') { 'b' } else { 'a' }, &id[1..]);
        assert!(open_box(&seal, &other_id, b).is_none());
        let mut other = seal;
        other[0] ^= 1;
        assert!(open_box(&other, id, b).is_none());
        let mut raw = data_encoding::BASE64URL_NOPAD.decode(b.as_bytes()).unwrap();
        for i in [0, 12, 40, 59] {
            raw[i] ^= 1;
            assert!(open_box(&seal, id, &data_encoding::BASE64URL_NOPAD.encode(&raw)).is_none(), "byte {i}");
            raw[i] ^= 1;
        }
        assert!(open_box(&seal, id, &data_encoding::BASE64URL_NOPAD.encode(&raw[..59])).is_none());
        assert!(open_box(&seal, id, &format!("{b}=")).is_none());
    }
}
