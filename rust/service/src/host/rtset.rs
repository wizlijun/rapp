//! The round table's themes and recruits in the center service (round-table data spec 2026-12-31 §2): the owner's, one set
//! for every device. The rules are `rapp_patrol::rtset`; the pictures go by `host::pics`, under each item's own number.
//!
//! `rt_set`: anybody reads (`ls`, `get`, `now`) and puts a candidate in (`submit`). `rt_set_own` (`ipc::OWNER_ONLY`) also
//! keeps one, chooses which is used, takes one out, and puts one in kept (`save`). An item goes up pictures first, then its
//! own document, then the list: one that breaks off is in no list, and done again goes through. `now` is what every device
//! shows, without the pictures: the theme and recruit used and what each Host wears.

use crate::center_doc::{get_with, open, try_edit_with};
use crate::host::face::{self, fail, Place};
use crate::host::pics::{self, scope_of, Blob};
use crate::host::wear::{doc_name, entries, files_out, now_ms, values};
use crate::outbox::send::Conn;
use crate::outbox::Dial;
use crate::state::State;
use rapp_patrol::rtset::{self, Kind, No};
use rapp_patrol::wear::{self, Now};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One item's pictures together, at most (spec §4).
fn max_of(kind: Kind) -> usize {
    match kind {
        Kind::Theme => 3 << 20,
        Kind::Recruit => 2 << 20,
    }
}

const NAME_MAX: usize = 40;

fn no(n: No) -> Value {
    fail(n.key())
}

/// `rt_set` (`own` false) and `rt_set_own`: `op` of `cmd` for its `kind`.
pub(crate) async fn run<D: Dial>(d: Option<&D>, at: &Place, cmd: &Value, own: bool, now: &Now) -> Value {
    let op = cmd["op"].as_str().unwrap_or("");
    if op == "now" {
        return shown(d, at).await;
    }
    if !own && matches!(op, "save" | "keep" | "use" | "rm") {
        return fail(crate::ipc::OWNER_REFUSED);
    }
    let Some(kind) = cmd["kind"].as_str().and_then(Kind::parse) else { return fail("usage") };
    let id = cmd["id"].as_str();
    let mut r = match (op, id) {
        ("ls", _) => {
            let (doc, c) = pics::doc_kept(d, &at.home, kind.doc()).await;
            json!({"ok": true, "set": doc, "center": c.is_some()})
        }
        ("get", _) => get(d, at, kind, id, &cmd["have"]).await,
        ("submit" | "save", _) => put_in(d, at, kind, cmd, op == "save", now).await,
        ("use", None) if cmd["default"] == true => step(d, at, kind, op, None, now).await,
        ("keep" | "use" | "rm", Some(id)) => step(d, at, kind, op, Some(id), now).await,
        _ => fail("usage"),
    };
    if r["ok"] == true {
        r["kind"] = cmd["kind"].clone();
    }
    r
}

/// Item `id`'s own document, if it is that one.
fn item_ok(doc: &Value, id: &str) -> bool {
    doc["id"] == id && doc["files"].is_object()
}

async fn get<D: Dial>(d: Option<&D>, at: &Place, kind: Kind, which: Option<&str>, have: &Value) -> Value {
    let (list, mut c) = pics::doc_kept(d, &at.home, kind.doc()).await;
    let id = match which {
        Some(w) => match rtset::find(&list, w, Some("kept")) {
            Ok(id) => id,
            Err(n) => return no(n),
        },
        None => match rtset::used(&list) {
            Some(id) => id.to_string(),
            None => return json!({"ok": true, "id": null, "config": null, "files": {}, "center": c.is_some()}),
        },
    };
    let item = pics::doc_on(&mut c, &at.home, &kind.item_doc(&id)).await;
    let center = c.is_some();
    if !item_ok(&item, &id) {
        return fail(if center { "broken" } else { "center_down" });
    }
    let of = &list["items"][id.as_str()];
    match files_out(c, at, scope_of(&id), &item["files"], have).await {
        Ok(files) => json!({"ok": true, "id": id, "name": of["name"], "status": of["status"], "config": item["config"], "files": files, "center": center}),
        Err(e) => fail(e),
    }
}

/// What the round table shows now, with every picture's sum and none of the pictures. `center` false: some of it is the
/// copy kept here.
async fn shown<D: Dial>(d: Option<&D>, at: &Place) -> Value {
    let (cards, center) = face::read_cards(d, at).await;
    let mut c = match d {
        Some(d) if center => open(d).await.ok(),
        _ => None,
    };
    let mut out = json!({"ok": true, "hosts": []});
    for (key, kind) in [("theme", Kind::Theme), ("recruit", Kind::Recruit)] {
        let list = pics::doc_on(&mut c, &at.home, kind.doc()).await;
        out[key] = Value::Null;
        if let Some(id) = rtset::used(&list) {
            let item = pics::doc_on(&mut c, &at.home, &kind.item_doc(id)).await;
            // One the list names and that is not there says so: whoever shows it stays with what it had.
            let files = if item_ok(&item, id) { &item["files"] } else { &Value::Null };
            out[key] = json!({"id": id, "name": list["items"][id]["name"], "config": item["config"], "files": files});
        }
    }
    let mut hosts = Vec::new();
    for card in rapp_patrol::face::cards(&cards).iter().filter(|c| c["status"] != "retired") {
        let doc = pics::doc_on(&mut c, &at.home, &doc_name(card["id"].as_str().unwrap_or_default())).await;
        if let Some(of) = wear::worn(&doc) {
            let o = &doc["outfits"][of];
            hosts.push(json!({"device": card["device"], "id": card["id"], "name": rapp_patrol::face::name_of(card), "outfit": of, "since": doc["worn"]["since"], "manifest": o["manifest"], "files": o["files"]}));
        }
    }
    out["hosts"] = json!(hosts);
    out["center"] = json!(c.is_some());
    out
}

/// A change of the list alone, and with `rm` of what it no longer names.
async fn step<D: Dial>(d: Option<&D>, at: &Place, kind: Kind, op: &str, which: Option<&str>, now: &Now) -> Value {
    let mut c = match face::writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let (iso, ms) = (now.iso(), now_ms(now));
    let wanted = match op {
        "keep" => Some("candidate"),
        "rm" => None,
        _ => Some("kept"),
    };
    let id = match which {
        None => None,
        Some(w) => match get_with(&mut c, kind.doc()).await {
            Err(e) => return fail(e),
            Ok((_, list)) => match rtset::find(&list, w, wanted) {
                Ok(id) => Some(id),
                Err(n) => return no(n),
            },
        },
    };
    let change = |doc: Value| match (op, id.as_deref()) {
        ("keep", Some(id)) => rtset::keep(&doc, id, &iso),
        ("rm", Some(id)) => rtset::rm(&doc, id, &iso),
        (_, id) => rtset::use_(&doc, id, &iso),
    };
    let doc = match try_edit_with(&mut c, kind.doc(), ms, &change).await {
        Err(e) => return fail(e),
        Ok(Err(n)) => return no(n),
        Ok(Ok(doc)) => doc,
    };
    pics::keep_doc(&at.home, kind.doc(), &doc);
    if let ("rm", Some(id)) = (op, id.as_deref()) {
        if let Ok((_, item)) = get_with(&mut c, &kind.item_doc(id)).await {
            drop_item(&mut c, kind, id, &item["files"], ms).await;
        }
    }
    json!({"ok": true, "id": id, "use": doc["use"], "center": true})
}

/// Empties an item no list names: its document and its pieces. Best effort, as `pics::clear`.
async fn drop_item(c: &mut Conn, kind: Kind, id: &str, files: &Value, ms: u64) {
    let _ = try_edit_with(c, &kind.item_doc(id), ms, &|old| if old.is_null() { Err(()) } else { Ok(Value::Null) }).await;
    pics::clear(c, scope_of(id), &values(files), None, ms).await;
}

/// An item put in: a candidate, or kept (and with `use` used at once). What it does not give comes from `base`, copied, so
/// that taking `base` out later takes nothing from it.
async fn put_in<D: Dial>(d: Option<&D>, at: &Place, kind: Kind, cmd: &Value, kept: bool, now: &Now) -> Value {
    let name = cmd["name"].as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() || name.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
        return fail("usage");
    }
    let none_given = cmd["files"].as_object().is_none_or(|m| m.is_empty());
    let mut blobs = match if none_given && cmd["base"].is_string() { Ok(Vec::new()) } else { pics::blobs_of(&cmd["files"]) } {
        Ok(b) => b,
        Err(e) => return e,
    };
    let mut c = match face::writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let list = match get_with(&mut c, kind.doc()).await {
        Ok((_, l)) => l,
        Err(e) => return fail(e),
    };
    let mut config = cmd["config"].clone();
    if let Some(base) = cmd["base"].as_str() {
        let base = match rtset::find(&list, base, Some("kept")) {
            Ok(b) => b,
            Err(n) => return no(n),
        };
        let item = match get_with(&mut c, &kind.item_doc(&base)).await {
            Ok((_, i)) if item_ok(&i, &base) => i,
            Ok(_) => return fail("broken"),
            Err(e) => return fail(e),
        };
        if config.is_null() {
            config = item["config"].clone();
            if kind == Kind::Theme && config["name"].is_string() {
                config["name"] = json!(name);
            }
        }
        for (n, f) in item["files"].as_object().into_iter().flatten() {
            if blobs.iter().any(|b| b.name == *n) {
                continue;
            }
            match pics::get_kept(Some(&mut c), &at.home, scope_of(&base), f).await {
                Ok(bytes) => blobs.push(Blob { name: n.clone(), mime: "image/webp", bytes }),
                Err(e) => return fail(e),
            }
        }
    }
    let sizes: BTreeMap<_, _> = blobs.iter().map(|b| (b.name.clone(), rapp_patrol::pic::size(&b.bytes))).collect();
    let bad = rtset::check(kind, &config, &sizes);
    if !bad.is_empty() {
        return json!({"ok": false, "error": "check", "problems": bad});
    }
    let (size, max) = (blobs.iter().map(|b| b.bytes.len()).sum::<usize>(), max_of(kind));
    if size > max {
        return json!({"ok": false, "error": "too_big", "size": size, "max": max});
    }
    let (iso, ms) = (now.iso(), now_ms(now));
    let id = kind.new_id(format!("{} {iso} {}", at.me, rand::random::<u64>()).as_bytes());
    let put_on = kept && cmd["use"] == true;
    let change = |doc: Value| {
        let doc = rtset::submit(&doc, &id, name, &at.me, &iso, size, kept)?;
        if put_on {
            rtset::use_(&doc, Some(&id), &iso)
        } else {
            Ok(doc)
        }
    };
    // The list's own limits are looked at before any picture goes up.
    if let Err(n) = change(list) {
        return no(n);
    }
    let files = entries(&blobs);
    let item = json!({"v": 1, "id": id, "config": config, "files": files});
    let sent = async {
        pics::put(&mut c, scope_of(&id), &blobs, ms).await?;
        let _same = try_edit_with(&mut c, &kind.item_doc(&id), ms, &|_| Ok::<_, ()>(item.clone())).await?;
        try_edit_with(&mut c, kind.doc(), ms, &change).await
    }
    .await;
    let doc = match sent {
        Ok(Ok(doc)) => doc,
        bad => {
            // The answer to the list's own write may be what got lost: only what no list names is taken away.
            if let Ok((_, there)) = get_with(&mut c, kind.doc()).await {
                if !there["items"][id.as_str()].is_object() {
                    drop_item(&mut c, kind, &id, &files, ms).await;
                }
            }
            return match bad {
                Ok(Err(n)) => no(n),
                Err(e) => fail(e),
                Ok(Ok(_)) => fail("status"),
            };
        }
    };
    pics::keep_doc(&at.home, kind.doc(), &doc);
    pics::keep_doc(&at.home, &kind.item_doc(&id), &item);
    for b in &blobs {
        pics::keep(&at.home, &b.bytes);
    }
    json!({"ok": true, "id": id, "name": name, "status": doc["items"][id.as_str()]["status"], "use": doc["use"], "bytes": size, "center": true})
}

/// `rt_set` and `rt_set_own` from the IPC.
pub(crate) async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(at) = face::place(state) else { return fail("no id") };
    let d = crate::center_doc::dest(state);
    run(d.as_ref(), &at, cmd, cmd["cmd"] == "rt_set_own", &Now::local()).await
}

#[cfg(test)]
#[path = "rtset_tests.rs"]
mod tests;
