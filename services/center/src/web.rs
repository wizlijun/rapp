//! What the builtins share for their requests and replies: the error replies, a JSON body read
//! with a limit, the query string, a name or id taken from a path, and the random `store` id.

use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response, StatusCode};
use serde_json::{json, Map, Value};

use crate::entry::{reply, Body};

/// The most a request body may take, unless a path says otherwise.
pub(crate) const MAX_BODY: usize = 2 * 1024 * 1024;
/// The most characters a name or id in a path may have.
pub(crate) const NAME_MAX: usize = 200;

pub(crate) fn not_found() -> Response<Body> {
    reply(StatusCode::NOT_FOUND, json!({"error": "not found"}))
}

pub(crate) fn not_allowed() -> Response<Body> {
    reply(StatusCode::METHOD_NOT_ALLOWED, json!({"error": "method not allowed"}))
}

pub(crate) fn bad() -> Response<Body> {
    reply(StatusCode::BAD_REQUEST, json!({"error": "bad request"}))
}

pub(crate) fn too_large() -> Response<Body> {
    reply(StatusCode::PAYLOAD_TOO_LARGE, json!({"error": "too large"}))
}

/// A write to the data directory failed: nothing was taken.
pub(crate) fn save_failed() -> Response<Body> {
    reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error": "save failed"}))
}

pub(crate) fn no_content() -> Response<Body> {
    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .body(Full::new(Bytes::new()).boxed())
        .expect("static response parts are valid")
}

/// A reply whose JSON is already a string.
pub(crate) fn reply_raw(status: StatusCode, body: String) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(body)).boxed())
        .expect("static response parts are valid")
}

/// Why a body is refused.
pub(crate) enum Refused {
    Bad,
    TooLarge,
}

impl Refused {
    pub(crate) fn reply(self) -> Response<Body> {
        match self {
            Refused::Bad => bad(),
            Refused::TooLarge => too_large(),
        }
    }
}

/// The body as a JSON object, read up to `max` bytes.
pub(crate) async fn read_object(req: Request<Incoming>, max: usize) -> Result<Map<String, Value>, Refused> {
    let body = match Limited::new(req.into_body(), max).collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => return Err(Refused::TooLarge),
    };
    match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(v)) => Ok(v),
        _ => Err(Refused::Bad),
    }
}

/// `%XX` decoded (and `+` as a space when `plus`), or None when it is not valid UTF-8 after.
pub(crate) fn decode(s: &str, plus: bool) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hex = s.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' if plus => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The value of `key` in the query string, decoded. Some(None): there, but not decodable.
pub(crate) fn param(query: Option<&str>, key: &str) -> Option<Option<String>> {
    query?.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (decode(k, true).as_deref() == Some(key)).then(|| decode(v, true))
    })
}

/// A number in the query: Ok(None) when it is not there, Err when it is not a non-negative integer.
pub(crate) fn param_u64(query: Option<&str>, key: &str) -> Result<Option<u64>, ()> {
    match param(query, key) {
        None => Ok(None),
        Some(Some(v)) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => v.parse().map(Some).map_err(|_| ()),
        Some(_) => Err(()),
    }
}

/// A name or id as the new builtins take it: not empty, no `/` or `\`, not starting with `.`,
/// no control character, at most 200 characters.
pub(crate) fn is_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && !s.contains(['/', '\\'])
        && !s.chars().any(char::is_control)
        && s.chars().count() <= NAME_MAX
}

/// One path segment as a name (URL-decoded, then [`is_name`]).
pub(crate) fn path_name(seg: &str) -> Option<String> {
    decode(seg, false).filter(|n| is_name(n))
}

/// A fresh random store id, without another dependency: `RandomState` is seeded randomly per
/// process and differs for every instance, and the time and pid are hashed in on top.
pub(crate) fn new_store() -> String {
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    format!("{:016x}", h.finish())
}

/// 16 lowercase hex characters.
pub(crate) fn is_store(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding() {
        assert_eq!(decode("a%2Fb%E4%B8%AD", false).as_deref(), Some("a/b中"));
        assert_eq!(decode("a+b", false).as_deref(), Some("a+b"));
        assert_eq!(decode("a+b", true).as_deref(), Some("a b"));
        assert_eq!(decode("%zz", false), None);
        assert_eq!(decode("%4", false), None);
        assert_eq!(decode("%ff", false), None);
    }

    #[test]
    fn query_params() {
        let q = Some("at=12&device=1%2F2&e=&n=x");
        assert_eq!(param(q, "device"), Some(Some("1/2".into())));
        assert_eq!(param(q, "none"), None);
        assert_eq!(param_u64(q, "at"), Ok(Some(12)));
        assert_eq!(param_u64(q, "none"), Ok(None));
        assert_eq!(param_u64(q, "e"), Err(()));
        assert_eq!(param_u64(q, "n"), Err(()));
        assert_eq!(param_u64(Some("at=-1"), "at"), Err(()));
        assert_eq!(param_u64(Some("at=99999999999999999999999"), "at"), Err(()));
        assert_eq!(param_u64(None, "at"), Ok(None));
    }

    #[test]
    fn names() {
        for ok in ["a", "claude.json", "20261202-101010-标题", &"x".repeat(200), "a.b", "-x"] {
            assert!(is_name(ok), "{ok}");
        }
        for no in ["", ".hidden", "..", "a/b", "a\\b", "a\nb", &"x".repeat(201)] {
            assert!(!is_name(no), "{no:?}");
        }
        assert_eq!(path_name("%E6%A0%87%E9%A2%98").as_deref(), Some("标题"));
        assert_eq!(path_name("a%2Fb"), None);
        assert_eq!(path_name("%2Ea"), None);
    }

    #[test]
    fn store_ids_are_16_lowercase_hex_and_differ() {
        let (a, b) = (new_store(), new_store());
        assert!(is_store(&a) && is_store(&b), "{a} {b}");
        assert_ne!(a, b);
    }
}
