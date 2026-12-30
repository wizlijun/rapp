//! Pictures in the center service, for what the round table shows (round-table data spec 2026-12-31 §4): each cut in
//! [`CHUNK`] pieces, `hfb-<scope>-<first 16 of the sha256>-<k>`, `{"data": base64}`, read by name only. The scope is the
//! eight characters of the card, theme or recruit whose list names them ([`scope_of`]), so clearing the pieces one list
//! no longer has looks at that list alone. (The identity cards' own pieces, `host::face`, are from before and have none.)

use crate::center_doc::{get_with, open, try_edit_with};
use crate::host::face::{fail, mime_of, put_file, read_json, sha_of, CHUNK};
use crate::outbox::send::Conn;
use crate::outbox::Dial;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The most pieces of one file: two digits, so a piece's name stays within the center service's 32 characters.
const PARTS_MAX: usize = 100;

/// One file: its name in the list, and what it is by its first bytes.
pub(crate) struct Blob {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The eight characters of an id such as `hf-abcd2345`, `th-…`, `rc-…`.
pub(crate) fn scope_of(id: &str) -> &str {
    id.get(3..).unwrap_or(id)
}

fn piece(scope: &str, sha: &str, k: usize) -> String {
    format!("hfb-{scope}-{}-{k}", &sha[..16])
}

/// `idle.webp`, `tint/idle.webp`: at most one folder, plain letters, nothing that leads elsewhere.
fn name_ok(n: &str) -> bool {
    let plain = |s: &str| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    n.len() <= 64 && n.ends_with(".webp") && n.split('/').count() <= 2 && n.split('/').all(plain)
}

/// The files of a command, `{name: base64}`; WebP only.
pub(crate) fn blobs_of(files: &Value) -> Result<Vec<Blob>, Value> {
    let map = files.as_object().filter(|m| !m.is_empty()).ok_or_else(|| fail("usage"))?;
    let mut out = Vec::new();
    for (name, v) in map {
        if !name_ok(name) {
            return Err(json!({"ok": false, "error": "bad_name", "file": name}));
        }
        let bytes = v.as_str().and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()).ok_or_else(|| fail("usage"))?;
        match mime_of(&bytes) {
            Some((mime @ "image/webp", _)) => out.push(Blob { name: name.clone(), mime, bytes }),
            _ => return Err(json!({"ok": false, "error": "not_webp", "file": name})),
        }
    }
    Ok(out)
}

/// What the list says of a file.
pub(crate) fn entry(b: &Blob) -> Value {
    json!({"mime": b.mime, "sha256": sha_of(&b.bytes), "size": b.bytes.len(), "parts": b.bytes.len().div_ceil(CHUNK)})
}

/// The sum and the number of pieces an entry gives, if they can be ones.
fn pieces_of(f: &Value) -> Option<(&str, usize)> {
    let sha = f["sha256"].as_str().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let parts = f["parts"].as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| (1..=PARTS_MAX).contains(n))?;
    Some((sha, parts))
}

/// Writes the pieces of `blobs`; one already there as it should be is left.
pub(crate) async fn put(c: &mut Conn, scope: &str, blobs: &[Blob], now_ms: u64) -> Result<(), &'static str> {
    for b in blobs {
        if b.bytes.len().div_ceil(CHUNK) > PARTS_MAX {
            return Err("too_big");
        }
        let sha = sha_of(&b.bytes);
        for (k, part) in b.bytes.chunks(CHUNK).enumerate() {
            let want = json!({"data": data_encoding::BASE64.encode(part)});
            let _same = try_edit_with(c, &piece(scope, &sha, k), now_ms, &|old| if old == want { Err(()) } else { Ok(want.clone()) }).await?;
        }
    }
    Ok(())
}

/// The file entry `f` names, checked by its sum; `broken` when a piece is missing or not the one.
pub(crate) async fn get(c: &mut Conn, scope: &str, f: &Value) -> Result<Vec<u8>, &'static str> {
    let (sha, parts) = pieces_of(f).ok_or("broken")?;
    let mut bytes = Vec::new();
    for k in 0..parts {
        let (_, v) = get_with(c, &piece(scope, sha, k)).await?;
        bytes.extend(v["data"].as_str().and_then(|s| data_encoding::BASE64.decode(s.as_bytes()).ok()).ok_or("broken")?);
    }
    if sha_of(&bytes) == sha {
        Ok(bytes)
    } else {
        Err("broken")
    }
}

/// Where this device keeps what it read of the round table's data: a cache, nothing is written there first.
fn kept(home: &Path) -> PathBuf {
    home.join("rt")
}

fn kept_file(home: &Path, sha: &str) -> PathBuf {
    kept(home).join("files").join(format!("{sha}.webp"))
}

/// Keeps a file as read or as sent.
pub(crate) fn keep(home: &Path, bytes: &[u8]) {
    let _ = put_file(&kept_file(home, &sha_of(bytes)), bytes);
}

/// The file entry `f` names: the copy kept here when it is that one, else from the center service, then kept.
pub(crate) async fn get_kept(c: Option<&mut Conn>, home: &Path, scope: &str, f: &Value) -> Result<Vec<u8>, &'static str> {
    let (sha, _) = pieces_of(f).ok_or("broken")?;
    if let Some(b) = std::fs::read(kept_file(home, sha)).ok().filter(|b| sha_of(b) == sha) {
        return Ok(b);
    }
    let bytes = get(c.ok_or("center_down")?, scope, f).await?;
    keep(home, &bytes);
    Ok(bytes)
}

/// Document `name` over a connection there may be, and kept; the connection failing, it is given up (`None`) and the copy
/// kept here is the answer.
pub(crate) async fn doc_on(c: &mut Option<Conn>, home: &Path, name: &str) -> Value {
    if let Some(conn) = c {
        match get_with(conn, name).await {
            Ok((_, doc)) => {
                keep_doc(home, name, &doc);
                return doc;
            }
            Err(_) => *c = None,
        }
    }
    read_json(&kept(home).join(format!("{name}.json"))).unwrap_or(Value::Null)
}

/// Document `name` from the center service, kept here as `<folder>/<name>.json`; not reached, that copy. With the
/// connection, when there is one: then the document is the center service's.
pub(crate) async fn doc_kept<D: Dial>(d: Option<&D>, home: &Path, name: &str) -> (Value, Option<Conn>) {
    let mut c = match d {
        Some(d) => open(d).await.ok(),
        None => None,
    };
    let doc = doc_on(&mut c, home, name).await;
    (doc, c)
}

pub(crate) fn keep_doc(home: &Path, name: &str, doc: &Value) {
    let _ = put_file(&kept(home).join(format!("{name}.json")), doc.to_string().as_bytes());
}

/// Whether `v` names the sum `sha` anywhere in it.
fn has_sha(v: &Value, sha: &str) -> bool {
    match v {
        Value::Object(m) => m.iter().any(|(k, v)| (k == "sha256" && v == sha) || has_sha(v, sha)),
        Value::Array(a) => a.iter().any(|v| has_sha(v, sha)),
        _ => false,
    }
}

/// Empties the pieces of the entries `gone`, but for those document `list` names (none: nothing else has this scope): the
/// center service keeps a document for good. Another device may be putting the same picture in, and leaves out a piece it
/// finds there. So the list is read right before each picture and right after it, and one named by then is put back;
/// whoever writes the list looks at its pieces once more after that ([`put`]). Best effort: what is left takes room and
/// nothing else.
pub(crate) async fn clear(c: &mut Conn, scope: &str, gone: &[Value], list: Option<&str>, now_ms: u64) {
    for (sha, parts) in gone.iter().filter_map(pieces_of) {
        if named(c, list, sha).await != Some(false) {
            continue;
        }
        let mut was = Vec::new();
        for k in 0..parts {
            let name = piece(scope, sha, k);
            let Ok((_, old)) = get_with(c, &name).await else { break };
            if !old.is_null() {
                let _ = try_edit_with(c, &name, now_ms, &|old| if old.is_null() { Err(()) } else { Ok(Value::Null) }).await;
                was.push((name, old));
            }
        }
        if named(c, list, sha).await != Some(false) {
            for (name, old) in was {
                let _ = try_edit_with(c, &name, now_ms, &|now| if now.is_null() { Ok(old.clone()) } else { Err(()) }).await;
            }
        }
    }
}

/// Whether `list` names the sum now; none when it cannot be read.
async fn named(c: &mut Conn, list: Option<&str>, sha: &str) -> Option<bool> {
    match list {
        None => Some(false),
        Some(list) => get_with(c, list).await.ok().map(|(_, doc)| has_sha(&doc, sha)),
    }
}

#[cfg(test)]
#[path = "pics_tests.rs"]
mod tests;
