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
    let change = |before: Option<Value>| {
        if backfill {
            voice::backfill_into(before, &cands[0].0, &cands[0].1, text, desc, device, &me, at_now, note)
        } else {
            voice::voices_into(before, &cands, text, desc, &me, &now)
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
    let (_, list) = match get_with(&mut c, &voice_files_doc(device)).await {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let old = list["files"].as_object().cloned().unwrap_or_default();
    let mut files = old.clone();
    files.retain(|k, _| !is_round(k));
    let entry = |b: &[u8], sha: &str| json!({"mime": "audio/wav", "sha256": sha, "size": b.len(), "parts": b.len().div_ceil(CHUNK)});
    if backfill {
        files.insert("voice".into(), entry(&wavs[0].0, &wavs[0].1));
    } else {
        // The pick before goes into the history under its version, its pieces kept.
        if voice::status(before.as_ref()) == "picked" {
            if let Some(f) = files.remove("voice") {
                let version = before.as_ref().and_then(|b| b["version"].as_u64()).unwrap_or(1);
                files.insert(format!("vh{version}"), f);
            }
        }
        for (n, (b, sha, _)) in wavs.iter().enumerate() {
            files.insert(format!("v{}", n + 1), entry(b, sha));
        }
    }
    let counted: usize = files.iter().filter(|(k, _)| !k.starts_with("vh")).map(|(_, f)| f["size"].as_u64().unwrap_or(0) as usize).sum();
    if counted > VOICE_FILES_MAX {
        return fail("too_big");
    }
    for (b, sha, _) in &wavs {
        for (k, piece) in b.chunks(CHUNK).enumerate() {
            let b64 = data_encoding::BASE64.encode(piece);
            if let Err(e) = try_edit_with(&mut c, &chunk_doc(sha, k), now_ms, &|_| Ok::<_, ()>(json!({"data": b64}))).await {
                return fail(e);
            }
        }
    }
    let new_list = json!({"v": 1, "device": device, "files": files});
    if let Err(e) = try_edit_with(&mut c, &voice_files_doc(device), now_ms, &|_| Ok::<_, ()>(new_list.clone())).await {
        return fail(e);
    }
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc: Value| Ok::<_, Fail>(voice::put_voice(&doc, device, &change(voice::voice_of(&doc, device))?))).await;
    let doc = match r {
        Err(e) => return fail(e),
        Ok(Err(f)) => return fail_of(f),
        Ok(Ok(doc)) => doc,
    };
    keep_cards(at, &doc);
    // The recordings no longer listed (the round before, not picked): cleared.
    let kept: Vec<&str> = files.values().filter_map(|f| f["sha256"].as_str()).collect();
    for sha in old.values().filter_map(|f| f["sha256"].as_str()).filter(|s| !kept.contains(s)) {
        clear_pieces(&mut c, sha, voice::VOICE_MAX.div_ceil(CHUNK), now_ms).await;
    }
    let owner = json!({"device": device});
    for (n, (b, _, _)) in wavs.iter().enumerate() {
        let name = if backfill { "voice".to_string() } else { format!("v{}", n + 1) };
        keep_pic(at, &voice_dir(device), &name, "audio/wav", b, &owner);
    }
    let mut out = json!({"ok": true, "voice": voice::voice_of(&doc, device), "center": true});
    if backfill {
        out["backfilled"] = json!(true);
    }
    out
}

/// The owner picked candidate `n` of the voice of `device`: the section, then the list (`voice` is the candidate's
/// entry: nothing goes up again).
pub(crate) async fn pick<D: Dial>(d: Option<&D>, at: &Place, device: &str, n: usize, now_ms: u64) -> Value {
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let now = now_text();
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc: Value| {
        let v = voice::voice_of(&doc, device).ok_or(Fail::Code("no voice"))?;
        Ok(voice::put_voice(&doc, device, &voice::pick_voice_into(v, n, &now)?))
    })
    .await;
    let doc = match r {
        Err(e) => return fail(e),
        Ok(Err(f)) => return fail_of(f),
        Ok(Ok(doc)) => doc,
    };
    keep_cards(at, &doc);
    let name = format!("v{n}");
    let r = try_edit_with(&mut c, &voice_files_doc(device), now_ms, &|mut list: Value| match list["files"].get(&name).cloned() {
        Some(f) => {
            list["files"]["voice"] = f;
            Ok(list)
        }
        None => Err(()),
    })
    .await;
    if let Err(e) = r {
        return fail(e);
    }
    json!({"ok": true, "voice": voice::voice_of(&doc, device), "center": true})
}

/// The audit line of a backfill that was taken (`host_voice_backfill`): whose voice, the device that gave it, the
/// recording, the owner's hour and message, the note.
pub(crate) fn backfill_event(device: &str, by: &str, r: &Value) -> Value {
    let p = &r["voice"]["picked"];
    json!({"device": device, "by": by, "sha256": p["sha256"], "at": p["at"], "wx": p["wx"], "note": p["note"]})
}

#[cfg(test)]
#[path = "face_voice_tests.rs"]
mod tests;
