//! The activation entry (spec 2026-12-03 relay multi-user §8.6): the activation page's Worker hands
//! over a new key's hash, sealed with a key only the activation code can give.

use data_encoding::BASE64URL_NOPAD;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::hmac;

/// nonce (12) ‖ ciphertext (32) ‖ tag (16).
pub const BOX_LEN: usize = 60;

/// The 32-byte key hash inside `b64` (base64url, no padding), sealed under `seal` with `id` (ASCII) as
/// associated data; None for anything else (bad encoding, wrong length, wrong key, changed bytes).
pub fn open_box(seal: &[u8; 32], id: &str, b64: &str) -> Option<[u8; 32]> {
    let raw = BASE64URL_NOPAD.decode(b64.as_bytes()).ok()?;
    if raw.len() != BOX_LEN {
        return None;
    }
    let (nonce, sealed) = raw.split_at(12);
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, seal).ok()?);
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut buf = sealed.to_vec();
    let plain = key.open_in_place(nonce, Aad::from(id.as_bytes()), &mut buf).ok()?;
    plain.try_into().ok()
}

/// What a successful activation answers with: hex(HMAC-SHA256(seal, "rapp activated/1" ‖ 0 ‖ id)).
pub fn proof(seal: &[u8; 32], id: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, seal);
    let mut ctx = hmac::Context::with_key(&key);
    ctx.update(b"rapp activated/1\0");
    ctx.update(id.as_bytes());
    data_encoding::HEXLOWER.encode(ctx.sign().as_ref())
}
