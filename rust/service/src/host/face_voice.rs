//! A Host's voice in the center service (onboard spec §3, §4; the backfill of 12-31), on its card (round-table data spec
//! 2026-12-31 §3.1).
//!
//! - The card's `voice_round`: the round, and the card's `voice`: the one the owner picked, as one voice sample
//!   (`rapp_patrol::face::voice`). Its recording is `voice` in the card's list of files (`host-face-<card id>`), the one
//!   before it `voice-old`, as [`super::face::put_voice`] keeps them; counted in the card's [`FILES_MAX`].
//! - `host-voice-<card id>`: the round's recordings, `{"v": 1, "id", "files": {"v1".."v5": {"mime": "audio/wav", "sha256",
//!   "size", "parts"}}}`, together at most [`voice::ROUND_MAX`], not counted in the card's. A pick lists the candidate's
//!   pieces as the card's `voice`: nothing goes up again.
//! - The pieces are the pictures' (`hfb-…`, [`CHUNK`]), cleared once no list of any card names them.
//!
//! A card first (`no card`), the backfill too. Only the device that has the voice service in the directory
//! (`svc:<device>:tts`) gives recordings (spec R3.4, `not_voice_maker`). The seven voices the owner locked in rapp-tts
//! before the cards had any are given once each the same way, as picked by the owner then, and only by 高桥's device
//! (`voice::BACKFILL_MAKER`; `backfill_maker` for another, even with the voice service): `backfill`. Picking is the
//! owner's (`host_face_pick` with `voice: true`).

use super::face::{chunk_doc, clear_pieces, fail, fail_of, files_doc, is_named, keep_pic, list_voice, now_text, sha_of, size_of, step_on, with_voice, writer, Place, CHUNK, DOC, FILES_MAX, VOICE};
use crate::center_doc::{get_with, try_edit_with};
use crate::outbox::send::Conn;
use crate::outbox::Dial;
use rapp_patrol::face::voice::{self, Wav};
use rapp_patrol::face;
use serde_json::{json, Value};

pub(crate) fn voice_files_doc(id: &str) -> String {
    format!("host-voice-{id}")
}

/// Where this device keeps its copy of the round's recordings of card `id`, in `host-face/`.
pub(crate) fn voice_dir(id: &str) -> String {
    format!("voice-{id}")
}

/// Whether `device` has the voice service (`svc:<device>:tts`) in the directory on `c`.
pub(crate) async fn is_voice_maker(c: &mut Conn, device: &str) -> Result<bool, &'static str> {
    let all = crate::who::get_all(c).await?;
    Ok(all["entries"][rapp_who::svc_id(device, "tts")]["rec"].is_object())
}

fn usage(m: &str) -> Value {
    json!({"ok": false, "error": "usage", "message": m})
}

fn too_big(size: usize, max: usize) -> Value {
    json!({"ok": false, "error": "too_big", "size": size, "max": max})
}

/// The time `now_ms` here, for the backfill's closing hour.
fn local_at(now_ms: u64) -> chrono::DateTime<chrono::FixedOffset> {
    let t = i64::try_from(now_ms).ok().and_then(chrono::DateTime::from_timestamp_millis);
    t.map_or_else(|| chrono::Local::now().fixed_offset(), |t| t.with_timezone(&chrono::Local).fixed_offset())
}

fn entry(b: &[u8], sha: &str) -> Value {
    json!({"mime": "audio/wav", "sha256": sha, "size": b.len(), "parts": b.len().div_ceil(CHUNK)})
}

/// The answer to a voice step: the card, and its voice in the spec's shape.
fn answer(r: Value) -> Value {
    if r["ok"] != true {
        return r;
    }
    let v = voice::section(&r["card"]);
    json!({"ok": true, "card": r["card"], "voice": v, "center": true})
}

/// The round's list of recordings `new` by name; `too_big` past [`voice::ROUND_MAX`].
pub(crate) fn round_files(new: &[(String, Value)]) -> Result<serde_json::Map<String, Value>, Value> {
    let files: serde_json::Map<String, Value> = new.iter().cloned().collect();
    let size: usize = files.values().map(|f| f["size"].as_u64().unwrap_or(0) as usize).sum();
    if size > voice::ROUND_MAX {
        return Err(too_big(size, voice::ROUND_MAX));
    }
    Ok(files)
}

/// A round of candidates for the voice of the Host on `device` given by this device (`files`: `{"data": base64}` each,
/// `text`, `desc`, `meta` one for each or none), or with `backfill` the one voice the owner locked before (`note` kept
/// with it). The directory, the card and every recording are looked at before anything is written; then the pieces, the
/// card, the lists. The pieces no longer named are cleared last.
pub(crate) async fn voices<D: Dial>(d: Option<&D>, at: &Place, device: &str, cmd: &Value, now_ms: u64) -> Value {
    match voices_on(d, at, device, cmd, now_ms).await {
        Ok(r) | Err(r) => r,
    }
}

async fn voices_on<D: Dial>(d: Option<&D>, at: &Place, device: &str, cmd: &Value, now_ms: u64) -> Result<Value, Value> {
    let mut c = writer(d).await?;
    if !is_voice_maker(&mut c, &at.me).await.map_err(fail)? {
        return Err(fail("not_voice_maker"));
    }
    let backfill = cmd["backfill"] == true;
    let given = cmd["files"].as_array().cloned().unwrap_or_default();
    if backfill && given.len() != 1 {
        return Err(usage("补录只交一段：东家锁定的那一段"));
    }
    if !(1..=voice::VOICES_MAX).contains(&given.len()) {
        return Err(usage("一轮交 1 到 5 段"));
    }
    let meta = match &cmd["meta"] {
        Value::Null => vec![Value::Null; given.len()],
        Value::Array(m) if m.len() == given.len() => m.clone(),
        _ => return Err(usage("--meta 要和录音一样多，按顺序一段一条")),
    };
    let mut wavs: Vec<(Vec<u8>, String, Wav)> = Vec::new();
    for (i, v) in given.iter().enumerate() {
        let bytes = v["data"].as_str().and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()).ok_or_else(|| fail("usage"))?;
        let w = voice::wav_info(&bytes).map_err(|m| json!({"ok": false, "error": "not_wav", "n": i + 1, "message": m}))?;
        let sha = sha_of(&bytes);
        wavs.push((bytes, sha, w));
    }
    let new: Vec<(String, Value)> = wavs.iter().enumerate().map(|(n, (b, sha, _))| (format!("v{}", n + 1), entry(b, sha))).collect();
    let round = if backfill { serde_json::Map::new() } else { round_files(&new)? };
    let (text, desc, note) = (cmd["text"].as_str().unwrap_or(""), cmd["desc"].as_str().unwrap_or(""), cmd["note"].as_str());
    let cands: Vec<(String, Wav, Value)> = wavs.iter().zip(meta).map(|((_, sha, w), m)| (sha.clone(), w.clone(), m)).collect();
    let (me, now, at_now) = (at.me.clone(), now_text(), local_at(now_ms));
    // When the owner last asked for three more voices (`rapp host onboard again`): a picked voice takes a round only after.
    let (_, tasks) = get_with(&mut c, super::onboard::DOC).await.map_err(fail)?;
    let asked_again = tasks["tasks"][device]["again"]["voice"].as_str().map(String::from);
    let change = |card: Value| {
        if backfill {
            voice::backfill_into(card, &cands[0].0, &cands[0].1, text, desc, device, &me, at_now, note)
        } else {
            voice::voices_into(card, &cands, text, desc, &me, &now, asked_again.as_deref())
        }
    };
    // Looked at first: no recording goes up for a card that would refuse it, nor past what a card holds.
    let (_, doc) = get_with(&mut c, DOC).await.map_err(fail)?;
    let card = face::card_of(&doc, device).ok_or_else(|| fail("no card"))?;
    change(card.clone()).map_err(fail_of)?;
    let id = card["id"].as_str().unwrap_or_default().to_string();
    let (_, files) = get_with(&mut c, &files_doc(&id)).await.map_err(fail)?;
    if backfill {
        let total = size_of(&with_voice(&files, &new[0].1));
        if total > FILES_MAX {
            return Err(too_big(total, FILES_MAX));
        }
    }
    let (_, old) = get_with(&mut c, &voice_files_doc(&id)).await.map_err(fail)?;
    for (b, sha, _) in &wavs {
        for (k, piece) in b.chunks(CHUNK).enumerate() {
            let b64 = data_encoding::BASE64.encode(piece);
            try_edit_with(&mut c, &chunk_doc(sha, k), now_ms, &|_| Ok::<_, ()>(json!({"data": b64}))).await.map_err(fail)?.ok();
        }
    }
    let r = step_on(&mut c, at, device, now_ms, &change).await;
    if r["ok"] != true {
        return Err(r);
    }
    if backfill {
        list_voice(&mut c, &id, &new[0].1, &files, now_ms).await?;
    }
    // A backfill leaves no candidates: the round's list is emptied.
    if !backfill || old["files"].as_object().is_some_and(|f| !f.is_empty()) {
        try_edit_with(&mut c, &voice_files_doc(&id), now_ms, &|_| Ok::<_, ()>(json!({"v": 1, "id": id, "files": round}))).await.map_err(fail)?.ok();
    }
    // The recordings of the round before: cleared, unless a list still names them (the pick is the card's `voice`).
    for sha in shas(&old) {
        if !is_named(&mut c, &sha).await {
            clear_pieces(&mut c, &sha, voice::VOICE_MAX.div_ceil(CHUNK), now_ms).await;
        }
    }
    for ((name, _), (b, _, _)) in new.iter().zip(&wavs) {
        if backfill {
            keep_pic(at, &id, VOICE, "audio/wav", b, &card);
        } else {
            keep_pic(at, &voice_dir(&id), name, "audio/wav", b, &card);
        }
    }
    let mut out = answer(r);
    if backfill {
        out["backfilled"] = json!(true);
    }
    Ok(out)
}

/// The sums a list of recordings names, each once.
fn shas(list: &Value) -> Vec<String> {
    let mut out: Vec<String> = list["files"].as_object().map(|f| f.values().filter_map(|e| e["sha256"].as_str().map(String::from)).collect()).unwrap_or_default();
    out.sort();
    out.dedup();
    out
}

/// The owner picked candidate `n` of the voice of the Host on `device`: the card (its round's pick, its voice sample),
/// then its list of files (`voice` is the candidate's entry, found by its sum: nothing goes up again; the one before
/// `voice-old`). A candidate whose recording is not listed is not picked (`no_recording`); one past what a card holds
/// neither (`too_big`).
pub(crate) async fn pick<D: Dial>(d: Option<&D>, at: &Place, device: &str, n: usize, now_ms: u64) -> Value {
    match pick_on(d, at, device, n, now_ms).await {
        Ok(r) | Err(r) => r,
    }
}

async fn pick_on<D: Dial>(d: Option<&D>, at: &Place, device: &str, n: usize, now_ms: u64) -> Result<Value, Value> {
    let mut c = writer(d).await?;
    let now = now_text();
    let change = |card: Value| voice::pick_voice_into(card, n, &now);
    let (_, doc) = get_with(&mut c, DOC).await.map_err(fail)?;
    let card = face::card_of(&doc, device).ok_or_else(|| fail("no card"))?;
    let sha = change(card.clone()).map_err(fail_of)?["voice"]["sha256"].clone();
    let id = card["id"].as_str().unwrap_or_default().to_string();
    let (_, round) = get_with(&mut c, &voice_files_doc(&id)).await.map_err(fail)?;
    let Some(e) = round["files"].as_object().and_then(|f| f.values().find(|e| e["sha256"] == sha && sha.is_string()).cloned()) else {
        return Err(json!({"ok": false, "error": "no_recording", "picked": false}));
    };
    let (_, files) = get_with(&mut c, &files_doc(&id)).await.map_err(fail)?;
    let total = size_of(&with_voice(&files, &e));
    if total > FILES_MAX {
        return Err(too_big(total, FILES_MAX));
    }
    let r = step_on(&mut c, at, device, now_ms, &change).await;
    if r["ok"] != true {
        return Err(r);
    }
    // The pick is written, its recording not listed: said so, as it is left.
    if let Err(e) = list_voice(&mut c, &id, &e, &files, now_ms).await {
        return Err(json!({"ok": false, "error": e["error"], "picked": true, "voice": voice::section(&r["card"])}));
    }
    Ok(answer(r))
}

/// The audit line of a backfill that was taken (`host_voice_backfill`): whose voice, the device that gave it, the
/// recording, the owner's hour and message, the note.
pub(crate) fn backfill_event(device: &str, by: &str, r: &Value) -> Value {
    let p = &r["voice"]["picked"];
    json!({"device": device, "by": by, "sha256": p["sha256"], "at": p["at"], "wx": p["wx"], "note": p["note"]})
}

/// The audit line of a backfill refused (`host_voice_backfill_refused`): whose voice, the device that gave it, why.
pub(crate) fn backfill_refused(device: &str, by: &str, cmd: &Value, r: &Value) -> Option<Value> {
    let refused = ["backfill_device", "backfill_done", "backfill_closed", "backfill_maker", "not_voice_maker"];
    let e = r["error"].as_str().filter(|e| refused.contains(e))?;
    (cmd["op"] == "voices" && cmd["backfill"] == true && r["ok"] != true).then(|| json!({"device": device, "by": by, "error": e}))
}

#[cfg(test)]
#[path = "face_voice_tests.rs"]
mod tests;
