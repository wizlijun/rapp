//! The owner's seat in `chat_ls` (owner-face spec, round-table spec §5.2): `call`, the name the seat says, worked out
//! as rApp's own round table does (gui/lib/roundtable/roundtable_scene.dart `rtCall`), and `owner_avatar`, the picture the
//! owner set in rApp's settings (「你的头像」, the synced document `owner-face`). A window that draws the table (the
//! round-table window) takes both from `rapp chat ls --json` and draws the owner's seat as rApp does.

use crate::state::State;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// The synced document's name in the center service's prefs, and its file in `devices/<id>/` (as `host-call`).
pub const FACE_DOC: &str = "owner-face";
pub const FACE_FILE: &str = "owner-face.json";

/// The most a picture may take, in bytes before base64 (rApp makes it 256 × 256 and smaller until it fits).
pub const FACE_MAX: usize = 64 * 1024;

/// How long a Host's call is used before its profile is asked again (rApp's own: every 10 minutes at most).
const CALL_EVERY: u64 = 600;
/// How soon a profile that could not be read is asked again.
const CALL_RETRY: u64 = 60;
/// How long `chat_ls` waits for a profile; past it the call last known (or none) is used.
const CALL_WAIT: Duration = Duration::from_secs(3);
/// How long the center service's copy of the picture is used before it is read again.
const FACE_EVERY: u64 = 30;

/// The devices whose Hosts' calls name the owner's seat: the Host in the seat of honour (none marked: the nearest), and
/// the nearest Host on the other side of the table. `seats`: the devices seated, nearest first (seat n is index n).
pub fn call_devices<'a>(seats: &'a [String], honor: Option<&str>) -> (Option<&'a str>, Option<&'a str>) {
    let at = seats.iter().position(|d| Some(d.as_str()) == honor).or(if seats.is_empty() { None } else { Some(0) });
    let Some(at) = at else { return (None, None) };
    // Seats alternate: 0 left, 1 right, 2 left… The other side is the other parity.
    let other = seats.iter().enumerate().find(|(n, _)| n % 2 != at % 2).map(|(_, d)| d.as_str());
    (Some(seats[at].as_str()), other)
}

/// What the owner's seat says (rtCall): how the Host in the seat of honour calls the owner; it has none, the nearest
/// Host on the other side; none either, nothing (the window then says its own word for 「你」).
pub fn call_for(seats: &[String], honor: Option<&str>, call_of: impl Fn(&str) -> Option<String>) -> Option<String> {
    let clean = |c: Option<String>| c.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
    let (first, other) = call_devices(seats, honor);
    clean(first.and_then(&call_of)).or_else(|| clean(other.and_then(&call_of)))
}

/// What is known of each device's Host's call: the call, the tag of its picture (so its bytes do not come again), and how
/// long it is used before its profile is asked again.
#[derive(Clone, Default)]
struct Known {
    call: Option<String>,
    tag: Option<String>,
    every: Duration,
}

fn known() -> &'static super::fresh::Each<Known> {
    static M: OnceLock<super::fresh::Each<Known>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// How long `chat_ls` waits for a profile asked for the first time; past it, the next call has it (chat-ls-fast). One known
/// is given at once and asked again beside.
const CALL_FIRST: Duration = Duration::from_millis(150);

/// How long `chat_say` with `spoken` waits for a profile asked for the first time (spoken-say); past it, owner.
const CALL_SAY_FIRST: Duration = Duration::from_secs(1);

/// `device`'s Host's call, for `chat_say` with `spoken` ([`super::spoken_hint`]): as [`call_of`], waited for a little longer
/// the first time.
pub async fn call_now(state: &Arc<State>, device: &str) -> Option<String> {
    call_within(state, device, CALL_SAY_FIRST).await
}

/// `device`'s Host's call (`profile.call` in its `host_profile`), read again when older than [`CALL_EVERY`].
async fn call_of(state: &Arc<State>, device: &str, _now: u64) -> Option<String> {
    call_within(state, device, CALL_FIRST).await
}

/// [`call_of`], waiting up to `first` for a profile asked for the first time.
async fn call_within(state: &Arc<State>, device: &str, first: Duration) -> Option<String> {
    let cell = known().of(device);
    let had = cell.last().map(|g| g.1);
    let ask = {
        let (state, device) = (state.clone(), device.to_string());
        move || async move {
            let ask = json!({"device": device, "avatar": had.as_ref().and_then(|k| k.tag.clone())});
            let r = tokio::time::timeout(CALL_WAIT, crate::ipc::host_profile_at(&state, &ask)).await.ok();
            let retry = Duration::from_secs(CALL_RETRY);
            match r {
                Some(r) if r["ok"] == true => Known {
                    call: r["call"].as_str().map(str::trim).filter(|c| !c.is_empty()).map(String::from),
                    tag: r["avatar"]["tag"].as_str().map(String::from),
                    every: Duration::from_secs(CALL_EVERY),
                },
                // No Host there, an older one, offline: what was known, asked again soon.
                Some(r) if r["error"].is_string() && r["error"] != "timeout" => Known { call: None, tag: None, every: retry },
                _ => Known { every: retry, ..had.unwrap_or_default() },
            }
        }
    };
    cell.get(|k| k.every, Duration::MAX, (Duration::ZERO, first), ask).await.and_then(|g| g.1.call)
}

/// [`call_for`] with the Hosts' profiles read (at most two, at once).
pub async fn call(state: &Arc<State>, seats: &[String], honor: Option<&str>, now: u64) -> Option<String> {
    let (first, other) = call_devices(seats, honor);
    let (a, b) = tokio::join!(
        async {
            match first {
                Some(d) => call_of(state, d, now).await,
                None => None,
            }
        },
        async {
            match other {
                Some(d) => call_of(state, d, now).await,
                None => None,
            }
        }
    );
    call_for(seats, honor, |d| if Some(d) == first { a.clone() } else if Some(d) == other { b.clone() } else { None })
}

/// The type of a PNG, JPEG or WebP by its first bytes.
fn mime_of(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// `owner_avatar` out of the document `doc` (`{"mime", "data", "set"}`, rApp's OwnerFaceDoc): `{"mime", "data",
/// "sha256"}`; none when it was cleared, is not a picture, or is over [`FACE_MAX`].
pub fn face_of(doc: &Value) -> Option<Value> {
    let bytes = data_encoding::BASE64.decode(doc["data"].as_str()?.as_bytes()).ok()?;
    if bytes.is_empty() || bytes.len() > FACE_MAX {
        return None;
    }
    let mime = mime_of(&bytes)?;
    let sum: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    Some(json!({"mime": mime, "data": data_encoding::BASE64.encode(&bytes), "sha256": sum}))
}

/// This device's copy (`devices/<id>/owner-face.json`, `{"at", "doc"}`, written by rApp here): (at, doc).
fn local_face(state: &State) -> Option<(u64, Value)> {
    let root = state.own_name.data_root()?;
    let id = crate::sink::own_id(state)?;
    let text = std::fs::read(rapp_net::config::device(root, &id).join(FACE_FILE)).ok()?;
    let j: Value = serde_json::from_slice(&text).ok()?;
    Some((j["at"].as_u64().unwrap_or(0), j["doc"].clone()))
}

/// The center service's copy, read again at most every [`FACE_EVERY`]: (at, doc). None without one.
pub(crate) async fn center_face(state: &Arc<State>, now: u64) -> Option<(u64, Value)> {
    type Held = Option<(u64, Option<(u64, Value)>)>;
    static HELD: OnceLock<Mutex<Held>> = OnceLock::new();
    let held = HELD.get_or_init(Default::default);
    if let Some((at, v)) = held.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if now.saturating_sub(at) < FACE_EVERY {
            return v;
        }
    }
    if !crate::center_doc::has_center(state) {
        return None;
    }
    let got = match crate::center_doc::get_doc(state, FACE_DOC).await {
        Ok((at, data)) if !data.is_null() => Some((at, data)),
        Ok(_) => None,
        // Not reached: what was read before.
        Err(_) => held.lock().unwrap_or_else(|e| e.into_inner()).clone().and_then(|h| h.1),
    };
    *held.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, got.clone()));
    got
}

/// Of this device's copy and the center service's, the one changed last.
pub fn newer(local: Option<(u64, Value)>, center: Option<(u64, Value)>) -> Option<Value> {
    match (local, center) {
        (Some(l), Some(c)) => Some(if c.0 > l.0 { c.1 } else { l.1 }),
        (Some(l), None) => Some(l.1),
        (None, Some(c)) => Some(c.1),
        (None, None) => None,
    }
}

/// `owner_avatar` for `chat_ls`: the owner's picture as last set on any of their devices, none when there is none. The
/// center service's copy ([`center_face`]) as given: `chat_ls` reads it beside (chat-ls-fast); this device's is read now.
pub fn face_with(state: &State, center: Option<(u64, Value)>) -> Option<Value> {
    newer(local_face(state), center).as_ref().and_then(face_of)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats(s: &[&str]) -> Vec<String> {
        s.iter().map(|d| d.to_string()).collect()
    }

    fn calls<'a>(m: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |d| m.iter().find(|(k, _)| *k == d).map(|(_, c)| c.to_string())
    }

    #[test]
    fn the_seat_of_honours_call() {
        let s = seats(&["a", "b", "c"]);
        assert_eq!(call_for(&s, Some("b"), calls(&[("a", "阿峻"), ("b", "峻哥")])).as_deref(), Some("峻哥"));
        assert_eq!(call_for(&s, Some("b"), calls(&[("b", "  峻哥 ")])).as_deref(), Some("峻哥"), "trimmed");
    }

    #[test]
    fn none_marked_is_the_nearest() {
        let s = seats(&["a", "b"]);
        assert_eq!(call_for(&s, None, calls(&[("a", "老板"), ("b", "峻哥")])).as_deref(), Some("老板"));
        assert_eq!(call_for(&s, Some("gone"), calls(&[("a", "老板")])).as_deref(), Some("老板"), "a seat of honour not seated");
    }

    #[test]
    fn no_call_there_is_the_nearest_on_the_other_side() {
        // Seat 1 is the honour (right): the other side is the even seats, the nearest of them seat 0.
        let s = seats(&["a", "b", "c", "d"]);
        assert_eq!(call_for(&s, Some("b"), calls(&[("a", "峻哥"), ("d", "老大")])).as_deref(), Some("峻哥"));
        // Seat 2 (left): the other side is seat 1, not seat 0 on its own side.
        assert_eq!(call_for(&s, Some("c"), calls(&[("a", "阿峻"), ("b", "峻哥")])).as_deref(), Some("峻哥"));
        assert_eq!(call_for(&s, Some("c"), calls(&[("a", "阿峻"), ("b", " ")])), None, "its own side is not asked");
        assert_eq!(call_devices(&s, Some("c")), (Some("c"), Some("b")));
    }

    #[test]
    fn no_profile_no_call() {
        assert_eq!(call_for(&seats(&["a", "b"]), Some("a"), |_| None), None);
        assert_eq!(call_for(&seats(&["a"]), Some("a"), calls(&[("a", "")])), None, "one seat, no call");
        assert_eq!(call_for(&[], None, calls(&[("a", "峻哥")])), None, "nobody seated");
        assert_eq!(call_devices(&[], Some("a")), (None, None));
    }

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];

    #[test]
    fn a_picture_is_given_with_its_type_and_sum() {
        let doc = json!({"mime": "image/png", "data": data_encoding::BASE64.encode(PNG), "set": 1});
        let f = face_of(&doc).unwrap();
        assert_eq!(f["mime"], "image/png");
        assert_eq!(data_encoding::BASE64.decode(f["data"].as_str().unwrap().as_bytes()).unwrap(), PNG);
        assert_eq!(f["sha256"].as_str().unwrap().len(), 64);
        assert_eq!(f["sha256"], face_of(&doc).unwrap()["sha256"], "the same bytes, the same sum");
        assert_eq!(f.as_object().unwrap().len(), 3, "mime, data, sha256 only");
        let jpg = json!({"mime": "image/png", "data": data_encoding::BASE64.encode(&[0xff, 0xd8, 0xff, 0xe0]), "set": 1});
        assert_eq!(face_of(&jpg).unwrap()["mime"], "image/jpeg", "the type is the bytes', whatever the document says");
    }

    #[test]
    fn no_picture_no_field() {
        assert_eq!(face_of(&json!({"data": null, "set": 5})), None, "cleared");
        assert_eq!(face_of(&json!({})), None);
        assert_eq!(face_of(&json!({"data": "not base64!"})), None);
        assert_eq!(face_of(&json!({"data": data_encoding::BASE64.encode(b"hello")})), None, "not a picture");
        let mut big = PNG.to_vec();
        big.resize(FACE_MAX + 1, 0);
        assert_eq!(face_of(&json!({"data": data_encoding::BASE64.encode(&big)})), None, "over the limit");
        big.truncate(FACE_MAX);
        assert!(face_of(&json!({"data": data_encoding::BASE64.encode(&big)})).is_some(), "at the limit");
    }

    #[test]
    fn the_copy_changed_last() {
        let (a, b) = (json!({"data": "a"}), json!({"data": "b"}));
        assert_eq!(newer(Some((5, a.clone())), Some((9, b.clone()))), Some(b.clone()));
        assert_eq!(newer(Some((9, a.clone())), Some((5, b.clone()))), Some(a.clone()));
        assert_eq!(newer(Some((5, a.clone())), Some((5, b.clone()))), Some(a.clone()), "the same: this device's");
        assert_eq!(newer(None, Some((1, b.clone()))), Some(b));
        assert_eq!(newer(Some((1, a.clone())), None), Some(a));
        assert_eq!(newer(None, None), None);
    }
}
