//! Identity cards in the center service (host-face spec 2026-12-30 §2.3, §2.5, §8.1; F1).
//!
//! - `host-face`: `{"v": 1, "cards": {"<card id>": card}}`, every Host's card, no pictures (`rapp_patrol::face`).
//! - `host-face-<card id>`: what pictures the card has, `{"v": 1, "id", "files": {"c1".."c3", "face", "turn", "full":
//!   {"mime", "sha256", "size", "parts"}}}`; and `voice`, the voice sample (round-table data spec 2026-12-31 §3.1), with the
//!   one before it as `voice-old`.
//! - `hfb-<first 16 of the sha256>-<k>`: the pictures, cut in [`CHUNK`] pieces as base64 (`{"data": …}`): the center service takes
//!   at most 256 KB a document (`prefs::MAX_DATA`), not the 4 MB the spec says. Each card's pictures at most [`FILES_MAX`].
//!   A center service from 2026-12-30 leaves them out of `GET /prefs/v1/all` and its watch (`prefs::BY_NAME_ONLY`), so the
//!   apps' settings sync does not pull them; one from before still does, and the apps ignore them. Here they are only ever
//!   read by name, with either.
//!
//! The copy on this device is kept by the card's own number, never the device's: `<home>/host-face/cards.json` (the whole
//! `host-face`), `<home>/host-face/<id>/` (the pictures and their list); and the card of this device's Host in its directory,
//! `.rapp-host/face/` (`card.json`, the sheets). With no center service reached what is read comes from the copy, and
//! nothing is written, here or there (`no_center` / `center_down`).
//!
//! Who may do what (spec §2.5): drafting is this device's Host's; candidates, sheets and a review any Host's, the device
//! that wrote each kept in the card; picking and sealing only the owner's (`host_face_pick`, `host_face_seal` are
//! `ipc::OWNER_ONLY`). The voice is this device's Host's to store until the card is sealed, then the owner's
//! (`host_face_voice`, owner only too).
//!
//! A Host's voice (onboard spec §3) is on its card: the round as `voice_round`, the one the owner picked as the voice
//! sample, the round's recordings in `host-voice-<card id>` ([`face_voice`]). `show` and `get` give it as `voice`, in the
//! spec's shape.

use crate::center_doc::{get_with, open, try_edit_with};
use crate::host::face_voice;
use crate::outbox::send::Conn;
use crate::outbox::Dial;
use crate::state::State;
use rapp_net::log::Lvl;
use rapp_patrol::face::{self, voice, Fail};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub const DOC: &str = "host-face";
/// A piece of a picture, before base64: 180 KB is 240 KB in base64, under the center service's 256 KB.
pub const CHUNK: usize = 180 * 1024;
/// A card's pictures and its voice together, at most (spec §2.3); the voice put aside does not count.
pub const FILES_MAX: usize = 3 << 20;
/// How long `chat ls` uses the cards it read last.
const CARDS_EVERY: u64 = 30;

pub(super) fn files_doc(id: &str) -> String {
    format!("host-face-{id}")
}

pub(super) fn chunk_doc(sha: &str, k: usize) -> String {
    format!("hfb-{}-{k}", &sha[..16])
}

/// Where this device keeps its copy and who it is.
pub(crate) struct Place {
    /// The service's home: the copy goes in `host-face/` there.
    pub home: PathBuf,
    /// This device's id.
    pub me: String,
    /// This device's Host's directory, if it has one.
    pub host_dir: Option<PathBuf>,
}

impl Place {
    pub(super) fn cache(&self) -> PathBuf {
        self.home.join("host-face")
    }
}

pub(super) fn fail(code: &str) -> Value {
    json!({"ok": false, "error": code})
}

pub(super) fn fail_of(f: Fail) -> Value {
    match f {
        Fail::Usage(m) => json!({"ok": false, "error": "usage", "message": m}),
        Fail::Clash(r) => json!({"ok": false, "error": "clash", "reasons": r}),
        Fail::Code(c) => fail(c),
    }
}

/// Writes `bytes` to `p` whole or not at all.
pub(super) fn put_file(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, p)
}

pub(super) fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

/// The type of a PNG, JPEG or WebP by its first bytes, and the extension it is saved with.
pub fn mime_of(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(("image/png", "png"))
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("image/jpeg", "jpg"))
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

fn ext_of(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        m => face::sound_ext(m).unwrap_or("webp"),
    }
}

pub(super) fn sha_of(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

pub(super) fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// The copy of this device's Host's own card in its directory (spec §2.3), when it is that Host's.
fn mirror_card(at: &Place, card: &Value) {
    if let (Some(dir), true) = (&at.host_dir, card["device"] == at.me.as_str()) {
        let _ = put_file(&dir.join(".rapp-host/face/card.json"), serde_json::to_string_pretty(card).unwrap_or_default().as_bytes());
    }
}

/// The cards as the center service has them, kept here; not reached, the copy. (doc, from the center service)
pub(super) async fn read_cards<D: Dial>(d: Option<&D>, at: &Place) -> (Value, bool) {
    if let Some(d) = d {
        if let Ok(mut c) = open(d).await {
            if let Ok((_, doc)) = get_with(&mut c, DOC).await {
                keep_cards(at, &doc);
                return (doc, true);
            }
        }
    }
    (read_json(&at.cache().join("cards.json")).unwrap_or(Value::Null), false)
}

pub(super) fn keep_cards(at: &Place, doc: &Value) {
    let _ = put_file(&at.cache().join("cards.json"), doc.to_string().as_bytes());
    for c in face::cards(doc) {
        mirror_card(at, &c);
    }
}

/// A connection for a write, or why there is none: no center service chosen, or it cannot be reached.
pub(super) async fn writer<D: Dial>(d: Option<&D>) -> Result<Conn, Value> {
    let d = d.ok_or_else(|| fail("no_center"))?;
    open(d).await.map_err(|_| fail("center_down"))
}

/// `host_face`'s answer to `cmd` (`op`: ls, show, draft, candidates, sheets, voice, review, voices, get; or, the owner's,
/// pick (the voice with `voice: true`), seal):
/// the center service by `d`, this device's copy at `at`, the time `now_ms`.
pub(crate) async fn run<D: Dial>(d: Option<&D>, at: &Place, cmd: &Value, now_ms: u64) -> Value {
    let op = cmd["op"].as_str().unwrap_or("");
    let device = cmd["device"].as_str().unwrap_or(&at.me).to_string();
    match op {
        "ls" => {
            let (doc, center) = read_cards(d, at).await;
            json!({"ok": true, "cards": face::cards(&doc).iter().map(face::ls_row).collect::<Vec<_>>(), "center": center})
        }
        "show" => {
            let (doc, center) = read_cards(d, at).await;
            // The card as it is (its `voice` is the sample), and the voice in the onboard spec's shape beside it.
            match face::card_of(&doc, &device) {
                Some(card) => json!({"ok": true, "voice": voice::section(&card), "card": card, "center": center}),
                None => json!({"ok": false, "error": "no card", "device": device, "center": center}),
            }
        }
        "get" => get(d, at, &device).await,
        "voices" => face_voice::voices(d, at, &device, cmd, now_ms).await,
        "pick" if cmd["voice"] == true => match cmd["n"].as_u64() {
            Some(n) => face_voice::pick(d, at, &device, n as usize, now_ms).await,
            None => fail("usage"),
        },
        "draft" => draft(d, at, cmd, now_ms).await,
        "candidates" | "sheets" => pictures(d, at, op, &device, cmd, now_ms).await,
        // As this device's Host. The owner's comes by `ipc`, from the command's name, never from a field here.
        "voice" => voice(d, at, &device, &cmd["file"], false, now_ms).await,
        "review" | "pick" | "seal" => {
            let (pass, note, n, words) = (cmd["pass"] == true, cmd["note"].as_str().map(String::from), cmd["n"].as_u64(), cmd["words"].as_str().map(String::from));
            let me = at.me.clone();
            let now = now_text();
            if op == "pick" && n.is_none() {
                return fail("usage");
            }
            step(d, at, &device, now_ms, &move |card| match op {
                "review" => face::review_into(card, pass, note.as_deref(), &me, &now),
                "pick" => face::pick_into(card, n.unwrap_or(0) as usize, words.as_deref(), &now),
                _ => face::seal_into(card, &now),
            })
            .await
        }
        _ => fail("usage"),
    }
}

/// One step of the card of the Host on `device` in the center service; refused, nothing is written.
async fn step<D: Dial>(d: Option<&D>, at: &Place, device: &str, now_ms: u64, change: &(dyn Fn(Value) -> Result<Value, Fail> + Sync)) -> Value {
    match writer(d).await {
        Ok(mut c) => step_on(&mut c, at, device, now_ms, change).await,
        Err(e) => e,
    }
}

async fn draft<D: Dial>(d: Option<&D>, at: &Place, cmd: &Value, now_ms: u64) -> Value {
    let card = cmd["card"].clone();
    let avoid: Vec<(String, String)> = cmd["avoid"].as_array().map(|a| a.iter().filter_map(|x| Some((x["name"].as_str()?.to_string(), x["color"].as_str()?.to_string()))).collect()).unwrap_or_default();
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let now = now_text();
    let seed = format!("{} {now_ms} {}", at.me, rand::random::<u64>());
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc: Value| face::draft_into(&doc, card.clone(), &at.me, &avoid, &now, seed.as_bytes()).map(|(doc, _)| doc)).await;
    match r {
        Err(e) => fail(e),
        Ok(Err(f)) => fail_of(f),
        Ok(Ok(doc)) => {
            keep_cards(at, &doc);
            json!({"ok": true, "card": face::card_of(&doc, &at.me), "center": true})
        }
    }
}

/// One picture as given: `{"data": base64}`, a PNG, JPEG or WebP.
struct Pic {
    bytes: Vec<u8>,
    mime: &'static str,
    sha: String,
}

fn pic_of(v: &Value) -> Result<Pic, Value> {
    let bytes = v["data"].as_str().and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()).ok_or_else(|| fail("usage"))?;
    let (mime, _) = mime_of(&bytes).ok_or_else(|| fail("not_image"))?;
    let sha = sha_of(&bytes);
    Ok(Pic { bytes, mime, sha })
}

/// Candidates (`files`: one for each option) or sheets (`face`, `turn`, `full`) for the card of the Host on `device`: the
/// pictures first, their list, then the card. The card's step is looked at before anything is written, and again as it
/// is written.
async fn pictures<D: Dial>(d: Option<&D>, at: &Place, op: &str, device: &str, cmd: &Value, now_ms: u64) -> Value {
    let given: Vec<(String, &Value)> = match op {
        "candidates" => cmd["files"].as_array().map(|a| a.iter().enumerate().map(|(n, v)| (format!("c{}", n + 1), v)).collect()).unwrap_or_default(),
        _ => ["face", "turn", "full"].iter().map(|k| (k.to_string(), &cmd[*k])).collect(),
    };
    if given.is_empty() || given.len() > 3 {
        return fail("usage");
    }
    let mut pics = Vec::new();
    for (name, v) in &given {
        match pic_of(v) {
            Ok(p) => pics.push((name.clone(), p)),
            Err(e) => return e,
        }
    }
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let me = at.me.clone();
    let now = now_text();
    let shas: Vec<String> = pics.iter().map(|p| p.1.sha.clone()).collect();
    let sheets = json!(pics.iter().map(|(n, p)| {
        let mut s = json!({"sha256": p.sha});
        if let Some(rapp_patrol::pic::Size { w, h, .. }) = rapp_patrol::pic::size(&p.bytes) {
            (s["w"], s["h"]) = (json!(w), json!(h));
        }
        (n.clone(), s)
    }).collect::<serde_json::Map<String, Value>>());
    let change = |card: Value| match op {
        "candidates" => face::candidates_into(card, &shas, &me, &now),
        _ => face::sheets_into(card, sheets.clone(), &me, &now),
    };
    // Looked at first: no picture goes up for a card that would refuse it.
    let card = match get_with(&mut c, DOC).await {
        Ok((_, doc)) => match face::card_of(&doc, device) {
            Some(card) => card,
            None => return fail("no card"),
        },
        Err(e) => return fail(e),
    };
    if let Err(f) = change(card.clone()) {
        return fail_of(f);
    }
    let id = card["id"].as_str().unwrap_or_default().to_string();
    let (_, list) = match get_with(&mut c, &files_doc(&id)).await {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let mut files = list["files"].as_object().cloned().unwrap_or_default();
    if op == "candidates" {
        files.retain(|k, _| !k.starts_with('c'));
    }
    let old: Vec<String> = given.iter().filter_map(|(n, _)| files.get(n).and_then(|f| f["sha256"].as_str()).map(String::from)).filter(|s| !shas.contains(s)).collect();
    for (n, p) in &pics {
        files.insert(n.clone(), json!({"mime": p.mime, "sha256": p.sha, "size": p.bytes.len(), "parts": p.bytes.len().div_ceil(CHUNK)}));
    }
    if size_of(&files) > FILES_MAX {
        return fail("too_big");
    }
    for (_, p) in &pics {
        if let Err(e) = put_pieces(&mut c, p, now_ms).await {
            return e;
        }
    }
    let list = json!({"v": 1, "id": id, "files": files});
    // The voice as it is by now: one stored while the pictures went up is not undone.
    let write = |now: Value| {
        let mut list = list.clone();
        for k in [VOICE, VOICE_OLD] {
            if now["files"][k].is_object() {
                list["files"][k] = now["files"][k].clone();
            }
        }
        Ok::<_, ()>(list)
    };
    if let Err(e) = try_edit_with(&mut c, &files_doc(&id), now_ms, &write).await {
        return fail(e);
    }
    let r = step_on(&mut c, at, device, now_ms, &change).await;
    // The pieces of the pictures put in place of others: cleared.
    for sha in &old {
        clear_pieces(&mut c, sha, FILES_MAX.div_ceil(CHUNK), now_ms).await;
    }
    for (n, p) in &pics {
        keep_pic(at, &id, n, p.mime, &p.bytes, &card);
    }
    r
}

/// The voice sample in a card's list of files, and the one it took the place of.
pub(super) const VOICE: &str = "voice";
const VOICE_OLD: &str = "voice-old";

/// What counts against [`FILES_MAX`].
pub(super) fn size_of(files: &serde_json::Map<String, Value>) -> usize {
    files.iter().filter(|(k, _)| *k != VOICE_OLD).map(|(_, f)| f["size"].as_u64().unwrap_or(0) as usize).sum()
}

async fn put_pieces(c: &mut Conn, p: &Pic, now_ms: u64) -> Result<(), Value> {
    for (k, piece) in p.bytes.chunks(CHUNK).enumerate() {
        let b64 = data_encoding::BASE64.encode(piece);
        try_edit_with(c, &chunk_doc(&p.sha, k), now_ms, &|_| Ok::<_, ()>(json!({"data": b64}))).await.map_err(fail)?.ok();
    }
    Ok(())
}

/// Whether any card's list of files, or of its voice's round (`face_voice`), in the center service names `sha`; not
/// known, it is taken to.
pub(super) async fn is_named(c: &mut Conn, sha: &str) -> bool {
    let Ok((_, doc)) = get_with(c, DOC).await else { return true };
    for card in face::cards(&doc) {
        let id = card["id"].as_str().unwrap_or_default();
        for list in [files_doc(id), face_voice::voice_files_doc(id)] {
            match get_with(c, &list).await {
                Ok((_, list)) if !list["files"].as_object().is_some_and(|f| f.values().any(|f| f["sha256"] == sha)) => {}
                _ => return true,
            }
        }
    }
    false
}

/// The files of the card's list `list` with `entry` as the voice, the one before (another) as `voice-old`.
pub(super) fn with_voice(list: &Value, entry: &Value) -> serde_json::Map<String, Value> {
    let mut files = list["files"].as_object().cloned().unwrap_or_default();
    if let Some(old) = files.insert(VOICE.into(), entry.clone()).filter(|f| f["sha256"] != entry["sha256"]) {
        files.insert(VOICE_OLD.into(), old);
    }
    files
}

/// The list of card `id` written with `entry` as its voice, from the list as it is then; the one put aside in `before`
/// (the list as read first) cleared after, unless a list still names it: two Hosts may have been given the same sample.
pub(super) async fn list_voice(c: &mut Conn, id: &str, entry: &Value, before: &Value, now_ms: u64) -> Result<(), Value> {
    try_edit_with(c, &files_doc(id), now_ms, &|list: Value| Ok::<_, ()>(json!({"v": 1, "id": id, "files": with_voice(&list, entry)}))).await.map_err(fail)?.ok();
    if let Some(sha) = before["files"][VOICE_OLD]["sha256"].as_str().filter(|s| *s != entry["sha256"]) {
        if !is_named(c, sha).await {
            clear_pieces(c, sha, FILES_MAX.div_ceil(CHUNK), now_ms).await;
        }
    }
    Ok(())
}

/// The voice sample `file` (`{"data": base64}`) for the card of the Host on `device`, asked by the owner or by this
/// device's Host. A refusal says it is of the voice (`of`): the words differ from the pictures'.
async fn voice<D: Dial>(d: Option<&D>, at: &Place, device: &str, file: &Value, owner: bool, now_ms: u64) -> Value {
    let mut r = put_voice(d, at, device, file, owner, now_ms).await.unwrap_or_else(|e| e);
    if r["ok"] != true {
        r["of"] = json!("voice");
    }
    r
}

/// The pieces first, then the card, which may refuse it (sealed meanwhile), and the list last: refused, what `get` gives
/// is as before.
async fn put_voice<D: Dial>(d: Option<&D>, at: &Place, device: &str, file: &Value, owner: bool, now_ms: u64) -> Result<Value, Value> {
    let bytes = file["data"].as_str().and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()).ok_or_else(|| fail("usage"))?;
    if bytes.len() > face::VOICE_MAX {
        return Err(json!({"ok": false, "error": "too_big", "size": bytes.len(), "max": face::VOICE_MAX}));
    }
    let (mime, _) = face::sound_of(&bytes).ok_or_else(|| fail("not_audio"))?;
    let p = Pic { sha: sha_of(&bytes), mime, bytes };
    let mut c = writer(d).await?;
    let now = now_text();
    let about = json!({"sha256": p.sha, "mime": p.mime, "size": p.bytes.len()});
    let change = |card: Value| face::voice_into(card, about.clone(), &at.me, owner, &now);
    let (_, doc) = get_with(&mut c, DOC).await.map_err(fail)?;
    let card = face::card_of(&doc, device).ok_or_else(|| fail("no card"))?;
    change(card.clone()).map_err(fail_of)?;
    let id = card["id"].as_str().unwrap_or_default().to_string();
    let entry = json!({"mime": p.mime, "sha256": p.sha, "size": p.bytes.len(), "parts": p.bytes.len().div_ceil(CHUNK)});
    let (_, list) = get_with(&mut c, &files_doc(&id)).await.map_err(fail)?;
    let total = size_of(&with_voice(&list, &entry));
    if total > FILES_MAX {
        return Err(json!({"ok": false, "error": "too_big", "size": total, "max": FILES_MAX}));
    }
    put_pieces(&mut c, &p, now_ms).await?;
    let r = step_on(&mut c, at, device, now_ms, &change).await;
    if r["ok"] != true {
        return Err(r);
    }
    list_voice(&mut c, &id, &entry, &list, now_ms).await?;
    keep_pic(at, &id, VOICE, p.mime, &p.bytes, &card);
    Ok(r)
}

pub(super) async fn step_on(c: &mut Conn, at: &Place, device: &str, now_ms: u64, change: &(dyn Fn(Value) -> Result<Value, Fail> + Sync)) -> Value {
    let r = try_edit_with(c, DOC, now_ms, &|doc: Value| {
        let card = face::card_of(&doc, device).ok_or(Fail::Code("no card"))?;
        Ok(face::put(&doc, &change(card)?))
    })
    .await;
    match r {
        Err(e) => fail(e),
        Ok(Err(f)) => fail_of(f),
        Ok(Ok(doc)) => {
            keep_cards(at, &doc);
            json!({"ok": true, "card": face::card_of(&doc, device), "center": true})
        }
    }
}

/// The pieces of the picture or recording `sha`, at most `parts`, cleared: the center service keeps a document for good.
pub(super) async fn clear_pieces(c: &mut Conn, sha: &str, parts: usize, now_ms: u64) {
    if sha.len() < 16 {
        return;
    }
    for k in 0..parts {
        if !matches!(get_with(c, &chunk_doc(sha, k)).await, Ok((_, Value::Object(_)))) {
            break;
        }
        let _ = try_edit_with(c, &chunk_doc(sha, k), now_ms, &|_| Ok::<_, ()>(Value::Null)).await;
    }
}

/// A picture, or the voice, of card `id` kept here, and in this device's Host's directory when the card is its own. A voice
/// of another type under the same name goes.
pub(super) fn keep_pic(at: &Place, id: &str, name: &str, mime: &str, bytes: &[u8], card: &Value) {
    let keep = |dir: PathBuf| {
        let _ = put_file(&dir.join(format!("{name}.{}", ext_of(mime))), bytes);
        if face::sound_ext(mime).is_some() {
            for (_, ext) in face::SOUNDS.iter().filter(|s| s.0 != mime) {
                let _ = std::fs::remove_file(dir.join(format!("{name}.{ext}")));
            }
        }
    };
    keep(at.cache().join(id));
    if let (Some(dir), true) = (&at.host_dir, card["device"] == at.me.as_str()) {
        keep(dir.join(".rapp-host/face"));
    }
}

/// The pictures of the card of the Host on `device`, its voice sample and the recordings of its voice's round (`rapp host
/// face get`): from the center service, each checked by its sum, and kept here; not reached, the copy kept here.
async fn get<D: Dial>(d: Option<&D>, at: &Place, device: &str) -> Value {
    let (doc, center) = read_cards(d, at).await;
    let Some(card) = face::card_of(&doc, device) else { return json!({"ok": false, "error": "no card", "device": device, "center": center}) };
    let id = card["id"].as_str().unwrap_or_default().to_string();
    let mut c = match (center, d) {
        (true, Some(d)) => open(d).await.ok(),
        _ => None,
    };
    let mut out = serde_json::Map::new();
    let mut from_center = c.is_some();
    from_center &= files_into(c.as_mut(), at, &files_doc(&id), &id, &card, &mut out).await;
    if voice::round_of(&card).is_some() {
        from_center &= files_into(c.as_mut(), at, &face_voice::voice_files_doc(&id), &face_voice::voice_dir(&id), &card, &mut out).await;
    }
    json!({"ok": true, "id": id, "device": device, "files": out, "voice": voice::section(&card), "center": from_center})
}

/// The files of the list `list` into `out`: from the center service by `c`, each checked by its sum and kept here in
/// `host-face/<dir>/` with the list; with no `c`, or the list not read, the copy kept there. True: from the center service.
async fn files_into(c: Option<&mut Conn>, at: &Place, list: &str, dir: &str, owner: &Value, out: &mut serde_json::Map<String, Value>) -> bool {
    let path = at.cache().join(dir);
    if let Some(c) = c {
        if let Ok((_, list)) = get_with(c, list).await {
            let _ = put_file(&path.join("files.json"), list.to_string().as_bytes());
            for (name, f) in list["files"].as_object().cloned().unwrap_or_default() {
                let (Some(sha), Some(mime)) = (f["sha256"].as_str(), f["mime"].as_str()) else { continue };
                let mut bytes = Vec::new();
                for k in 0..f["parts"].as_u64().unwrap_or(0) as usize {
                    match get_with(c, &chunk_doc(sha, k)).await {
                        Ok((_, v)) => match v["data"].as_str().and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()) {
                            Some(b) => bytes.extend(b),
                            None => break,
                        },
                        Err(_) => break,
                    }
                }
                if sha_of(&bytes) != sha {
                    continue;
                }
                keep_pic(at, dir, &name, mime, &bytes, owner);
                out.insert(name, json!({"mime": mime, "sha256": sha, "data": data_encoding::BASE64.encode(&bytes)}));
            }
            return true;
        }
    }
    let list = read_json(&path.join("files.json")).unwrap_or(Value::Null);
    for (name, f) in list["files"].as_object().cloned().unwrap_or_default() {
        let (Some(sha), Some(mime)) = (f["sha256"].as_str(), f["mime"].as_str()) else { continue };
        let Ok(bytes) = std::fs::read(path.join(format!("{name}.{}", ext_of(mime)))) else { continue };
        if sha_of(&bytes) == sha {
            out.insert(name, json!({"mime": mime, "sha256": sha, "data": data_encoding::BASE64.encode(&bytes)}));
        }
    }
    false
}

/// This device's place; none before it has an id.
pub(super) fn place(state: &Arc<State>) -> Option<Place> {
    let me = crate::sink::own_id(state)?;
    Some(Place { home: state.home.clone(), me, host_dir: crate::host::settings::host_dir(state) })
}

/// `cmd` with a device named by its name as its id.
pub(super) fn with_device_id(state: &Arc<State>, cmd: &Value) -> Value {
    let mut cmd = cmd.clone();
    if let Some(dev) = cmd["device"].as_str().and_then(|w| crate::chat::fetch::device(state, w)) {
        cmd["device"] = json!(dev.id);
    }
    cmd
}

/// `host_face`, `host_face_pick`, `host_face_seal`, `host_face_voice` from the IPC: a device named by its name is its id.
pub(crate) async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(at) = place(state) else { return fail("no id") };
    let mut cmd = with_device_id(state, cmd);
    match cmd["cmd"].as_str() {
        Some("host_face_pick") => cmd["op"] = json!("pick"),
        Some("host_face_seal") => cmd["op"] = json!("seal"),
        _ if matches!(cmd["op"].as_str(), Some("pick" | "seal")) => return fail(crate::ipc::OWNER_REFUSED),
        _ => {}
    }
    let device = cmd["device"].as_str().unwrap_or(&at.me).to_string();
    let d = crate::center_doc::dest(state);
    if cmd["cmd"] == "host_face_voice" {
        return voice(d.as_ref(), &at, &device, &cmd["file"], true, rapp_net::audit::now_ms()).await;
    }
    let r = run(d.as_ref(), &at, &cmd, rapp_net::audit::now_ms()).await;
    if r["ok"] == true {
        if cmd["op"] == "pick" {
            crate::host::onboard::after_pick(state, &device).await;
        } else if r["backfilled"] == true {
            state.log.event(Lvl::Info, "host_voice_backfill", face_voice::backfill_event(&device, &at.me, &r));
        }
    } else if let Some(e) = face_voice::backfill_refused(&device, &at.me, &cmd, &r) {
        state.log.event(Lvl::Warn, "host_voice_backfill_refused", e);
    }
    r
}

/// The cards for `chat ls`, read again at most every [`CARDS_EVERY`] seconds: (doc, from the center service).
pub(crate) async fn cards_now(state: &Arc<State>, now: u64) -> Value {
    static HELD: OnceLock<Mutex<Option<(u64, Value)>>> = OnceLock::new();
    let held = HELD.get_or_init(Default::default);
    if let Some((t, v)) = held.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if now.saturating_sub(t) < CARDS_EVERY {
            return v;
        }
    }
    let Some(at) = place(state) else { return Value::Null };
    let d = crate::center_doc::dest(state);
    let (doc, _) = read_cards(d.as_ref(), &at).await;
    *held.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, doc.clone()));
    doc
}

#[cfg(test)]
#[path = "face_tests.rs"]
mod tests;
