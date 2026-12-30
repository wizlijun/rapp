//! A Host's voice in the center service (onboard spec §3, §4; the backfill of 12-31).
//!
//! - `host-face` `voices: {"<device>": voice}`: the section, by device and not on the card (`rapp_patrol::face::voice`).
//! - `host-voice-<device>`: what recordings the voice has, `{"v": 1, "device", "files": {"v1".."v5", "voice", "vh<version>":
//!   {"mime": "audio/wav", "sha256", "size", "parts"}}}`: `v*` the round's candidates, `voice` the one the owner picked (the
//!   same pieces as its candidate), `vh<n>` the pick of version `n` once the owner wanted another (spec R3.5).
//! - The pieces are the pictures' (`hfb-…`, [`CHUNK`]). A round and its pick together at most [`VOICE_FILES_MAX`]; the earlier
//!   picks are not counted, and never cleared.
//!
//! Only the device that has the voice service in the directory (`svc:<device>:tts`) gives recordings (spec R3.4,
//! `not_voice_maker`). The seven voices the owner locked in rapp-tts before the cards had any are given once each the same
//! way, as picked by the owner then (`backfill`). Picking is the owner's (`host_face_pick` with `voice: true`).

use super::face::{chunk_doc, clear_pieces, fail, fail_of, keep_cards, keep_pic, now_text, sha_of, writer, Place, CHUNK, DOC};
use crate::center_doc::{get_with, try_edit_with};
use crate::outbox::send::Conn;
use crate::outbox::Dial;
use rapp_patrol::face::voice::{self, Wav};
use rapp_patrol::face::Fail;
use serde_json::{json, Value};

/// A voice's candidates and its pick together, at most: five of 2 MB and the one picked.
pub const VOICE_FILES_MAX: usize = 12 << 20;

pub(crate) fn voice_files_doc(device: &str) -> String {
    format!("host-voice-{device}")
}

/// Where this device keeps its copy of the recordings of the voice of `device`, in `host-face/`.
pub(crate) fn voice_dir(device: &str) -> String {
    format!("voice-{device}")
}

/// Every voice in the document `host-face`, by device (for `chat ls` and onboarding).
#[cfg_attr(not(test), allow(dead_code))] // `chat ls` and onboarding read it next (onboard plan Task 3).
pub(crate) fn voices_doc(doc: &Value) -> &Value {
    &doc["voices"]
}

/// Whether `device` has the voice service (`svc:<device>:tts`) in the directory on `c`.
pub(crate) async fn is_voice_maker(c: &mut Conn, device: &str) -> Result<bool, &'static str> {
    let all = crate::who::get_all(c).await?;
    Ok(all["entries"][rapp_who::svc_id(device, "tts")]["rec"].is_object())
}

/// A candidate of this round's: `v1`…`v5`.
fn is_round(name: &str) -> bool {
    name.strip_prefix('v').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn usage(m: &str) -> Value {
    json!({"ok": false, "error": "usage", "message": m})
}

/// The time `now_ms` here, for the backfill's closing hour.
fn local_at(now_ms: u64) -> chrono::DateTime<chrono::FixedOffset> {
    let t = i64::try_from(now_ms).ok().and_then(chrono::DateTime::from_timestamp_millis);
    t.map_or_else(|| chrono::Local::now().fixed_offset(), |t| t.with_timezone(&chrono::Local).fixed_offset())
}

/// A round of candidates for the voice of `device` given by this device (`files`: `{"data": base64}` each, `text`,
/// `desc`, `meta` one for each or none), or with `backfill` the one voice the owner locked before (`note` kept with it).
/// The directory and every recording are looked at before anything is written; then the pieces, their list, the section.
/// The pieces no longer listed are cleared last.
pub(crate) async fn voices<D: Dial>(d: Option<&D>, at: &Place, device: &str, cmd: &Value, now_ms: u64) -> Value {
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    match is_voice_maker(&mut c, &at.me).await {
        Ok(true) => {}
        Ok(false) => return fail("not_voice_maker"),
        Err(e) => return fail(e),
    }
    let backfill = cmd["backfill"] == true;
    let given = cmd["files"].as_array().cloned().unwrap_or_default();
    if backfill && given.len() != 1 {
        return usage("补录只交一段：东家锁定的那一段");
    }
    if !(1..=voice::VOICES_MAX).contains(&given.len()) {
        return usage("一轮交 1 到 5 段");
    }
    let meta = match &cmd["meta"] {
        Value::Null => vec![Value::Null; given.len()],
        Value::Array(m) if m.len() == given.len() => m.clone(),
        _ => return usage("--meta 要和录音一样多，按顺序一段一条"),
    };
    let mut wavs: Vec<(Vec<u8>, String, Wav)> = Vec::new();
    for (i, v) in given.iter().enumerate() {
        let Some(bytes) = v["data"].as_str().and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()) else { return fail("usage") };
        match voice::wav_info(&bytes) {
            Ok(w) => {
                let sha = sha_of(&bytes);
                wavs.push((bytes, sha, w));
            }
            Err(m) => return json!({"ok": false, "error": "not_wav", "n": i + 1, "message": m}),
        }
    }
    let (text, desc, note) = (cmd["text"].as_str().unwrap_or(""), cmd["desc"].as_str().unwrap_or(""), cmd["note"].as_str());
    let cands: Vec<(String, Wav, Value)> = wavs.iter().zip(meta).map(|((_, sha, w), m)| (sha.clone(), w.clone(), m)).collect();
    let (me, now, at_now) = (at.me.clone(), now_text(), local_at(now_ms));
    // When the owner last asked for three more voices (`rapp host onboard again`): a picked voice takes a round only after.
    let asked_again = match get_with(&mut c, super::onboard::DOC).await {
        Ok((_, doc)) => doc["tasks"][device]["again"]["voice"].as_str().map(String::from),
        Err(e) => return fail(e),
    };
    let change = |before: Option<Value>| {
        if backfill {
            voice::backfill_into(before, &cands[0].0, &cands[0].1, text, desc, device, &me, at_now, note)
        } else {
            voice::voices_into(before, &cands, text, desc, &me, &now, asked_again.as_deref())
        }
    };
    // Looked at first: no recording goes up for a voice that would refuse it.
    let before = match get_with(&mut c, DOC).await {
        Ok((_, doc)) => voice::voice_of(&doc, device),
        Err(e) => return fail(e),
    };
    if let Err(f) = change(before.clone()) {
        return fail_of(f);
    }
    let entry = |b: &[u8], sha: &str| json!({"mime": "audio/wav", "sha256": sha, "size": b.len(), "parts": b.len().div_ceil(CHUNK)});
    let new: Vec<(String, Value)> = if backfill {
        vec![("voice".into(), entry(&wavs[0].0, &wavs[0].1))]
    } else {
        wavs.iter().enumerate().map(|(n, (b, sha, _))| (format!("v{}", n + 1), entry(b, sha))).collect()
    };
    // The pick before goes into the history under its version, its pieces kept.
    let moved = (!backfill && voice::status(before.as_ref()) == "picked").then(|| before.as_ref().and_then(|b| b["version"].as_u64()).unwrap_or(1));
    match get_with(&mut c, &voice_files_doc(device)).await {
        Ok((_, list)) => {
            if let Err(e) = files_after(&list, moved, &new) {
                return fail(e);
            }
        }
        Err(e) => return fail(e),
    }
    for (b, sha, _) in &wavs {
        for (k, piece) in b.chunks(CHUNK).enumerate() {
            let b64 = data_encoding::BASE64.encode(piece);
            if let Err(e) = try_edit_with(&mut c, &chunk_doc(sha, k), now_ms, &|_| Ok::<_, ()>(json!({"data": b64}))).await {
                return fail(e);
            }
        }
    }
    // Made from the list as it is when written: a pick that came meanwhile is kept.
    let old = std::sync::Mutex::new(Value::Null);
    let r = try_edit_with(&mut c, &voice_files_doc(device), now_ms, &|list: Value| {
        let files = files_after(&list, moved, &new)?;
        *old.lock().unwrap_or_else(|e| e.into_inner()) = list;
        Ok(json!({"v": 1, "device": device, "files": files}))
    })
    .await;
    let written = match r {
        Err(e) | Ok(Err(e)) => return fail(e),
        Ok(Ok(list)) => list,
    };
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc: Value| Ok::<_, Fail>(voice::put_voice(&doc, device, &change(voice::voice_of(&doc, device))?))).await;
    let doc = match r {
        Err(e) => return fail(e),
        Ok(Err(f)) => return fail_of(f),
        Ok(Ok(doc)) => doc,
    };
    keep_cards(at, &doc);
    // The recordings no longer listed (the round before, not picked): cleared; never the pick nor one in the history.
    let old = old.into_inner().unwrap_or_else(|e| e.into_inner());
    for sha in to_clear(&old, &written, voice::voice_of(&doc, device).as_ref()) {
        clear_pieces(&mut c, &sha, voice::VOICE_MAX.div_ceil(CHUNK), now_ms).await;
    }
    let owner = json!({"device": device});
    for ((name, _), (b, _, _)) in new.iter().zip(&wavs) {
        keep_pic(at, &voice_dir(device), name, "audio/wav", b, &owner);
    }
    let mut out = json!({"ok": true, "voice": voice::voice_of(&doc, device), "center": true});
    if backfill {
        out["backfilled"] = json!(true);
    }
    out
}

/// The list of recordings after a round (or the backfill), `new` by name, from the list `list` as it is: the candidates
/// before dropped; with `moved` the pick under `vh<moved>`. `too_big` when the round and its pick are past
/// [`VOICE_FILES_MAX`].
pub(crate) fn files_after(list: &Value, moved: Option<u64>, new: &[(String, Value)]) -> Result<serde_json::Map<String, Value>, &'static str> {
    let mut files = list["files"].as_object().cloned().unwrap_or_default();
    files.retain(|k, _| !is_round(k));
    if let Some(version) = moved {
        if let Some(f) = files.remove("voice") {
            files.insert(format!("vh{version}"), f);
        }
    }
    for (name, e) in new {
        files.insert(name.clone(), e.clone());
    }
    let counted: usize = files.iter().filter(|(k, _)| !k.starts_with("vh")).map(|(_, f)| f["size"].as_u64().unwrap_or(0) as usize).sum();
    if counted > VOICE_FILES_MAX {
        return Err("too_big");
    }
    Ok(files)
}

/// The recordings to clear once `new` replaced `old` (both lists): those of `old` not in `new`, and never the pick of
/// the `section` nor one in its history.
pub(crate) fn to_clear(old: &Value, new: &Value, section: Option<&Value>) -> Vec<String> {
    let shas = |l: &Value| -> Vec<String> { l["files"].as_object().map(|f| f.values().filter_map(|e| e["sha256"].as_str().map(String::from)).collect()).unwrap_or_default() };
    let mut kept = shas(new);
    if let Some(s) = section {
        kept.extend(s["picked"]["sha256"].as_str().map(String::from));
        kept.extend(s["history"].as_array().into_iter().flatten().filter_map(|h| h["sha256"].as_str().map(String::from)));
    }
    let mut out: Vec<String> = shas(old).into_iter().filter(|s| !kept.contains(s)).collect();
    out.sort();
    out.dedup();
    out
}

/// The owner picked candidate `n` of the voice of `device`: the section, then the list (`voice` is the entry with the
/// candidate's sum: nothing goes up again). A candidate whose recording is not listed is not picked (`no_recording`).
pub(crate) async fn pick<D: Dial>(d: Option<&D>, at: &Place, device: &str, n: usize, now_ms: u64) -> Value {
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let now = now_text();
    let change = |doc: &Value| -> Result<Value, Fail> {
        let v = voice::voice_of(doc, device).ok_or(Fail::Code("no voice"))?;
        voice::pick_voice_into(v, n, &now)
    };
    let sha = match get_with(&mut c, DOC).await {
        Ok((_, doc)) => match change(&doc) {
            Ok(v) => v["picked"]["sha256"].clone(),
            Err(f) => return fail_of(f),
        },
        Err(e) => return fail(e),
    };
    let listed = |list: &Value, sha: &Value| list["files"].as_object().and_then(|f| f.values().find(|e| e["sha256"] == *sha && sha.is_string()).cloned());
    match get_with(&mut c, &voice_files_doc(device)).await {
        Ok((_, list)) if listed(&list, &sha).is_some() => {}
        Ok(_) => return json!({"ok": false, "error": "no_recording", "picked": false}),
        Err(e) => return fail(e),
    }
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc: Value| Ok(voice::put_voice(&doc, device, &change(&doc)?))).await;
    let doc = match r {
        Err(e) => return fail(e),
        Ok(Err(f)) => return fail_of(f),
        Ok(Ok(doc)) => doc,
    };
    keep_cards(at, &doc);
    let v = voice::voice_of(&doc, device);
    let sha = v.as_ref().map_or(Value::Null, |v| v["picked"]["sha256"].clone());
    let r = try_edit_with(&mut c, &voice_files_doc(device), now_ms, &|mut list: Value| match listed(&list, &sha) {
        Some(f) => {
            list["files"]["voice"] = f;
            Ok(list)
        }
        None => Err(()),
    })
    .await;
    match r {
        Err(e) => fail(e),
        // The pick is written, its recording not listed: said so, as it is left.
        Ok(Err(())) => json!({"ok": false, "error": "no_recording", "picked": true, "voice": v}),
        Ok(Ok(_)) => json!({"ok": true, "voice": v, "center": true}),
    }
}

/// The audit line of a backfill that was taken (`host_voice_backfill`): whose voice, the device that gave it, the
/// recording, the owner's hour and message, the note.
pub(crate) fn backfill_event(device: &str, by: &str, r: &Value) -> Value {
    let p = &r["voice"]["picked"];
    json!({"device": device, "by": by, "sha256": p["sha256"], "at": p["at"], "wx": p["wx"], "note": p["note"]})
}

/// The audit line of a backfill refused (`host_voice_backfill_refused`): whose voice, the device that gave it, why.
pub(crate) fn backfill_refused(device: &str, by: &str, cmd: &Value, r: &Value) -> Option<Value> {
    let refused = ["backfill_device", "backfill_done", "backfill_closed", "not_voice_maker"];
    let e = r["error"].as_str().filter(|e| refused.contains(e))?;
    (cmd["op"] == "voices" && cmd["backfill"] == true && r["ok"] != true).then(|| json!({"device": device, "by": by, "error": e}))
}

#[cfg(test)]
#[path = "face_voice_tests.rs"]
mod tests;
