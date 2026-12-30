//! The Hosts' wardrobes in the center service (round-table data spec 2026-12-31 §3.2): `host-wear-<card id>`, by the
//! identity card's own number, never the device's. The rules are `rapp_patrol::wear`; the pictures go by `host::pics`.
//!
//! `host_wear`: anybody reads any Host's (`ls`, `get`); a change is this device's own Host's only. `host_wear_any`
//! changes any Host's and is the owner's (`ipc::OWNER_ONLY`). A change looks at the card and the rules first, then sends
//! the pictures, then writes the wardrobe, then clears the pieces nothing names any more: one that breaks off leaves the
//! wardrobe as it was, and done again goes through. With no center service reached, reading uses the copy kept here and
//! nothing is written.

use crate::center_doc::{get_with, try_edit_with};
use crate::host::face::{self, fail, Place};
use crate::host::pics::{self, scope_of, Blob};
use crate::outbox::send::Conn;
use crate::outbox::Dial;
use crate::state::State;
use rapp_patrol::wear::{self, By, Now, Refused};
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};

/// One outfit's pictures together, at most (spec §4).
pub(crate) const OUTFIT_MAX: usize = 2 << 20;
/// The states every outfit has a picture of.
pub(crate) const STATES: [&str; 4] = ["idle", "work", "report", "wait"];

pub(crate) fn doc_name(card: &str) -> String {
    format!("host-wear-{card}")
}

fn refused(r: Refused) -> Value {
    json!({"ok": false, "error": "refused", "reason": r.key(), "message": r.words()})
}

/// An outfit's name as its `character.json` has it: `l<level>-<kind>`, or `legacy` without one.
fn outfit_name(manifest: &Value) -> Option<String> {
    let o = &manifest["outfit"];
    if o.is_null() {
        return Some("legacy".into());
    }
    let (level, kind) = (o["level"].as_u64().filter(|l| *l <= 9)?, o["kind"].as_str()?);
    let plain = !kind.is_empty() && kind.len() <= 32 && kind.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    plain.then(|| format!("l{level}-{kind}"))
}

/// The pictures of a character (an outfit, a recruit): the four states, and a mask for any of them, nothing else; at most
/// `max` bytes together.
pub(crate) fn character_files(files: &Value, max: usize) -> Result<Vec<Blob>, Value> {
    let blobs = pics::blobs_of(files)?;
    let known = |n: &str| STATES.iter().any(|s| n == format!("{s}.webp") || n == format!("tint/{s}.webp"));
    if let Some(b) = blobs.iter().find(|b| !known(&b.name)) {
        return Err(json!({"ok": false, "error": "bad_name", "file": b.name}));
    }
    if let Some(s) = STATES.iter().find(|s| !blobs.iter().any(|b| b.name == format!("{s}.webp"))) {
        return Err(json!({"ok": false, "error": "missing", "file": format!("{s}.webp")}));
    }
    let size: usize = blobs.iter().map(|b| b.bytes.len()).sum();
    if size > max {
        return Err(json!({"ok": false, "error": "too_big", "size": size, "max": max}));
    }
    Ok(blobs)
}

/// Every file as the list has it: `{name: entry}`.
pub(crate) fn entries(blobs: &[Blob]) -> Value {
    Value::Object(blobs.iter().map(|b| (b.name.clone(), pics::entry(b))).collect())
}

/// The files `entries` names as an answer has them: all of them or none. One whose sum is in `have` (the asker has it)
/// goes without its bytes.
pub(crate) async fn files_out(mut c: Option<Conn>, at: &Place, scope: &str, entries: &Value, have: &Value) -> Result<Value, &'static str> {
    let mut out = Map::new();
    for (name, f) in entries.as_object().into_iter().flatten() {
        if have.as_array().is_some_and(|h| h.contains(&f["sha256"])) {
            out.insert(name.clone(), json!({"mime": f["mime"], "sha256": f["sha256"]}));
            continue;
        }
        let bytes = pics::get_kept(c.as_mut(), &at.home, scope, f).await?;
        out.insert(name.clone(), json!({"mime": f["mime"], "sha256": f["sha256"], "data": data_encoding::BASE64.encode(&bytes)}));
    }
    Ok(Value::Object(out))
}

/// `host_wear` (`any` false) and `host_wear_any`: `op` of `cmd` for the Host on its `device`, or on this one.
pub(crate) async fn run<D: Dial>(d: Option<&D>, at: &Place, cmd: &Value, any: bool, now: &Now) -> Value {
    let op = cmd["op"].as_str().unwrap_or("");
    let device = cmd["device"].as_str().unwrap_or(&at.me).to_string();
    let reads = matches!(op, "ls" | "get");
    if !reads && !any && device != at.me {
        return fail(crate::ipc::OWNER_REFUSED);
    }
    let by = match &cmd["by"] {
        // With the owner's token it is the owner, unless a Host says it is its own doing.
        Value::Null if any => Some(By::Owner),
        Value::Null => Some(By::Host),
        v => v.as_str().and_then(By::parse),
    };
    // Moving house (`import`) is the owner's: not gated, and as of when it was worn.
    if cmd["moved"] == true && by == Some(By::Host) {
        return fail("usage");
    }
    let (Some(by), true) = (by, matches!(op, "ls" | "get" | "add" | "wear" | "back" | "hold" | "off" | "rm")) else { return fail("usage") };
    let (cards, center) = face::read_cards(d, at).await;
    let Some(card) = rapp_patrol::face::card_of(&cards, &device) else { return json!({"ok": false, "error": "no card", "device": device, "center": center}) };
    let id = card["id"].as_str().unwrap_or_default().to_string();
    if !rapp_patrol::face::is_id(&id) {
        return fail("no card");
    }
    let mut r = match op {
        "ls" => {
            let (doc, c) = pics::doc_kept(d, &at.home, &doc_name(&id)).await;
            json!({"ok": true, "wardrobe": doc, "center": c.is_some()})
        }
        "get" => get(d, at, &id, cmd["outfit"].as_str(), &cmd["have"]).await,
        "add" => add(d, at, &id, cmd, by, now).await,
        _ => {
            if matches!(op, "wear" | "rm") && !cmd["outfit"].is_string() || op == "hold" && !cmd["on"].is_boolean() {
                return fail("usage");
            }
            step(d, at, &id, now, op, cmd, by).await
        }
    };
    if r["ok"] == true {
        r["id"] = json!(id);
        r["device"] = json!(device);
    }
    r
}

async fn get<D: Dial>(d: Option<&D>, at: &Place, id: &str, outfit: Option<&str>, have: &Value) -> Value {
    let (doc, c) = pics::doc_kept(d, &at.home, &doc_name(id)).await;
    let center = c.is_some();
    let which = match outfit {
        Some(o) => match wear::find(&doc, o) {
            Some(o) => o,
            None => return refused(Refused::UnknownOutfit),
        },
        None => match wear::worn(&doc) {
            Some(o) => o.to_string(),
            None => return json!({"ok": true, "outfit": null, "manifest": null, "files": {}, "center": center}),
        },
    };
    let o = &doc["outfits"][which.as_str()];
    match files_out(c, at, scope_of(id), &o["files"], have).await {
        Ok(files) => json!({"ok": true, "outfit": which, "manifest": o["manifest"], "files": files, "center": center}),
        Err(e) => fail(e),
    }
}

/// A change of the wardrobe without pictures to send.
async fn step<D: Dial>(d: Option<&D>, at: &Place, id: &str, now: &Now, op: &str, cmd: &Value, by: By) -> Value {
    let outfit = cmd["outfit"].as_str().unwrap_or_default();
    let mut c = match face::writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let seen: Mutex<Option<Value>> = Mutex::new(None);
    let gone: Mutex<Value> = Mutex::new(Value::Null);
    let change = |doc: Value| {
        // What was worn when this change first looked: the owner's change since then stands.
        let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
        let seen = seen.get_or_insert_with(|| doc["worn"].clone());
        match op {
            "wear" if cmd["moved"] == true => wear::bring_on(&doc, outfit, cmd["since"].as_str(), now),
            "wear" => wear::wear(&doc, outfit, by, now, Some(seen)),
            "back" => wear::back(&doc, now),
            "off" => wear::off(&doc, by, now, Some(seen)),
            "hold" => Ok(wear::hold(&doc, id, cmd["on"] == true)),
            _ => wear::rm(&doc, outfit).map(|(doc, files)| {
                *gone.lock().unwrap_or_else(|e| e.into_inner()) = files;
                doc
            }),
        }
    };
    let ms = now_ms(now);
    let doc = match try_edit_with(&mut c, &doc_name(id), ms, &change).await {
        Err(e) => return fail(e),
        Ok(Err(r)) => return refused(r),
        Ok(Ok(doc)) => doc,
    };
    pics::keep_doc(&at.home, &doc_name(id), &doc);
    let gone = gone.into_inner().unwrap_or_else(|e| e.into_inner());
    pics::clear(&mut c, scope_of(id), &values(&gone), Some(&doc_name(id)), ms).await;
    json!({"ok": true, "outfit": wear::worn(&doc), "worn": doc["worn"], "hold": doc["hold"], "center": true})
}

pub(crate) fn values(entries: &Value) -> Vec<Value> {
    entries.as_object().map(|m| m.values().cloned().collect()).unwrap_or_default()
}

pub(crate) fn now_ms(now: &Now) -> u64 {
    now.utc.timestamp_millis().max(0) as u64
}

/// An outfit put in, and with `wear` put on. The gates holding the wearing back, it is kept all the same (`kept`): the
/// pictures are drawn, and it can go on another day.
async fn add<D: Dial>(d: Option<&D>, at: &Place, id: &str, cmd: &Value, by: By, now: &Now) -> Value {
    let manifest = &cmd["manifest"];
    let Some(name) = manifest.is_object().then(|| outfit_name(manifest)).flatten() else { return fail("usage") };
    let blobs = match character_files(&cmd["files"], OUTFIT_MAX) {
        Ok(b) => b,
        Err(e) => return e,
    };
    let files = entries(&blobs);
    let made_at = if cmd["made_at"].is_string() { &cmd["made_at"] } else { &manifest["source"]["made_at"] };
    let outfit = json!({"name": name, "level": manifest["outfit"]["level"], "kind": manifest["outfit"]["kind"], "made_at": made_at, "manifest": manifest, "files": files});
    let mut c = match face::writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let new = wear::new_outfit_id(format!("{id} {} {}", now.iso(), rand::random::<u64>()).as_bytes());
    let (put_on, moved) = (cmd["wear"] == true, cmd["moved"] == true);
    // The wardrobe with this outfit in it, and its number there.
    let put_in = |doc: &Value| {
        if moved {
            return wear::bring(doc, id, outfit.clone(), &new, now);
        }
        let doc = wear::add(doc, id, outfit.clone(), &new, by, now)?;
        let of = wear::find(&doc, &name).unwrap_or_default();
        Ok((doc, of))
    };
    let doc_name = doc_name(id);
    // The rules are looked at before any picture goes up.
    let before = match get_with(&mut c, &doc_name).await {
        Ok((_, doc)) => doc,
        Err(e) => return fail(e),
    };
    if let Err(r) = put_in(&before) {
        return refused(r);
    }
    let (scope, ms) = (scope_of(id), now_ms(now));
    if let Err(e) = pics::put(&mut c, scope, &blobs, ms).await {
        return fail(e);
    }
    let held: Mutex<(Option<Refused>, String)> = Mutex::default();
    let change = |doc: Value| {
        let (doc, of) = put_in(&doc)?;
        let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
        *held = (None, of);
        if !put_on {
            return Ok(doc);
        }
        match wear::wear(&doc, &held.1, by, now, Some(&before["worn"])) {
            Ok(doc) => Ok(doc),
            Err(r) => {
                held.0 = Some(r);
                Ok(doc)
            }
        }
    };
    let doc = match try_edit_with(&mut c, &doc_name, ms, &change).await {
        Ok(Ok(doc)) => doc,
        no => {
            // Not written: the pieces sent for it are nobody's, unless the wardrobe as it is names them.
            pics::clear(&mut c, scope, &values(&files), Some(&doc_name), ms).await;
            return match no {
                Ok(Err(r)) => refused(r),
                Err(e) => fail(e),
                Ok(Ok(_)) => fail("status"),
            };
        }
    };
    pics::keep_doc(&at.home, &doc_name, &doc);
    for b in &blobs {
        pics::keep(&at.home, &b.bytes);
    }
    // A piece found there before may have been cleared since, its outfit taken out elsewhere (`pics::clear`).
    if let Err(e) = pics::put(&mut c, scope, &blobs, ms).await {
        return fail(e);
    }
    let (held, kept) = held.into_inner().unwrap_or_else(|e| e.into_inner());
    match held {
        Some(r) => {
            let mut v = refused(r);
            v["kept"] = json!(true);
            v["outfit"] = json!(kept);
            v
        }
        None => json!({"ok": true, "outfit": kept, "name": name, "worn": doc["worn"], "center": true}),
    }
}

/// `host_wear` and `host_wear_any` from the IPC.
pub(crate) async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(at) = face::place(state) else { return fail("no id") };
    let cmd = face::with_device_id(state, cmd);
    let d = crate::center_doc::dest(state);
    run(d.as_ref(), &at, &cmd, cmd["cmd"] == "host_wear_any", &Now::local()).await
}

#[cfg(test)]
#[path = "wear_tests.rs"]
mod tests;
