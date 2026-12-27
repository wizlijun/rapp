//! `rapp center prefs`: what the center service this device uses keeps: one line per settings
//! document (name, time, size), then each other builtin's size from `/v1/health`. Never the
//! contents. The service's address comes from the local service's IPC (`state` → `url`).

use serde_json::Value;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const WAIT: Duration = Duration::from_secs(10);

pub async fn prefs() {
    let (r, ..) = crate::call(serde_json::json!({"cmd":"state"})).await;
    let Some(url) = r["url"].as_str().filter(|u| !u.is_empty()) else { crate::fail("没有在用的中心服务") };
    let all = match get(url, "/prefs/v1/all").await {
        Ok((200, v)) => v,
        Ok((404, _)) => crate::fail("这个中心服务太旧，没有设置同步"),
        Ok((code, _)) => crate::fail(&format!("中心服务回了 {code}")),
        Err(e) => crate::fail(&format!("连不上中心服务（{url}）：{e}")),
    };
    // An older service has no `size`: then only the documents.
    let health = get(url, "/v1/health").await.map(|(_, v)| v).unwrap_or(Value::Null);
    print!("{}", table(url, &all, &health, &local_time));
}

/// Why a document of the center service could not be read or written.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    /// This device's own service does not answer, so the address is not known.
    NoService,
    /// No center service is in use.
    NoCenter,
    /// It keeps no settings documents.
    TooOld,
    /// No connection, or no whole reply; the text says where and how.
    Offline(String),
    /// It answered, but not with what was asked for.
    Reply(String),
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Why::NoService => crate::NOT_RUNNING,
            Why::NoCenter => "没有在用中心服务",
            Why::TooOld => "这个中心服务太旧，没有设置同步",
            Why::Offline(w) | Why::Reply(w) => w,
        })
    }
}

fn offline(url: &str, e: String) -> Why {
    Why::Offline(format!("连不上中心服务（{url}）：{e}"))
}

/// The address of the center service this device's local service uses.
pub(crate) async fn url() -> Result<String, Why> {
    let r = crate::ipc::call(serde_json::json!({"cmd":"state"}), Duration::from_secs(3)).await.map_err(|_| Why::NoService)?;
    r["url"].as_str().filter(|u| !u.is_empty()).map(str::to_string).ok_or(Why::NoCenter)
}

/// A reply body that is a document: `{"at": u64, "data": …}`.
fn as_doc(v: &Value) -> Option<(u64, Value)> {
    Some((v.get("at")?.as_u64()?, v.get("data")?.clone()))
}

/// `GET /prefs/v1/<name>` → (at, data); a document that is not there is (0, Null).
pub(crate) async fn get_doc(url: &str, name: &str) -> Result<(u64, Value), Why> {
    match get(url, &format!("/prefs/v1/{name}")).await {
        Ok((200, v)) => as_doc(&v).ok_or_else(|| Why::Reply("中心服务回的不是文档".into())),
        Ok((404, _)) => Err(Why::TooOld),
        Ok((code, _)) => Err(Why::Reply(format!("中心服务回了 {code}"))),
        Err(e) => Err(offline(url, e)),
    }
}

/// `GET <path>` of a builtin that answers 200 with JSON; 404 is a service without it.
pub(crate) async fn get_path(url: &str, path: &str) -> Result<Value, Why> {
    match get(url, path).await {
        Ok((200, v)) => Ok(v),
        Ok((404, _)) => Err(Why::TooOld),
        Ok((code, _)) => Err(Why::Reply(format!("中心服务回了 {code}"))),
        Err(e) => Err(offline(url, e)),
    }
}

/// What a write came to.
#[derive(Debug, PartialEq)]
pub(crate) enum Put {
    Done,
    /// `base` was old; the copy the service has now.
    Stale { at: u64, data: Value },
}

/// `PUT /prefs/v1/<name>` with `{"at","base","data"}`: 204 is Done, 409 is Stale.
pub(crate) async fn put_doc(url: &str, name: &str, at: u64, base: u64, data: &Value) -> Result<Put, Why> {
    let body = serde_json::json!({"at": at, "base": base, "data": data});
    match request("PUT", url, &format!("/prefs/v1/{name}"), Some(&body)).await {
        Ok((204, _)) => Ok(Put::Done),
        // Without a readable copy this is an error: writing over it blind would lose other projects.
        Ok((409, v)) => as_doc(&v).map(|(at, data)| Put::Stale { at, data }).ok_or_else(|| Why::Reply("中心服务说文档变了，但没回新的那份".into())),
        Ok((code, _)) => Err(Why::Reply(format!("中心服务回了 {code}"))),
        Err(e) => Err(offline(url, e)),
    }
}

/// Read, change, write; on Stale change the copy that came back and write once more.
/// Two Stale in a row is an Err. The written `at` is always after the one it replaces.
pub(crate) async fn edit_doc(url: &str, name: &str, now: u64, change: &dyn Fn(Value) -> Value) -> Result<(), Why> {
    let (mut base, mut data) = get_doc(url, name).await?;
    for _ in 0..2 {
        let next = change(data);
        match put_doc(url, name, now.max(base.saturating_add(1)), base, &next).await? {
            Put::Done => return Ok(()),
            Put::Stale { at, data: theirs } => (base, data) = (at, theirs),
        }
    }
    Err(Why::Reply("中心服务上的设置一直在变，没写成".into()))
}

/// The lines printed, `time` turning milliseconds into a local time.
pub fn table(url: &str, all: &Value, health: &Value, time: &dyn Fn(u64) -> String) -> String {
    let mut out = format!("中心服务 {url}，store {}
", all["store"].as_str().unwrap_or("不明"));
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let doc = |d: &Value| {
        let at = d["at"].as_u64().unwrap_or(0);
        let when = if at == 0 { "—".to_string() } else { time(at) };
        (when, format!("{} 字节", data_size(&d["data"])))
    };
    if let Some(m) = all.as_object() {
        // `workspace` beside `projects` is its old name, not another document; a later one is (the service went
        // back to the version before, which changes only that).
        let at = |k: &str| m.get(k).and_then(|d| d["at"].as_u64());
        let twice = |k: &str| k == "workspace" && at("projects").is_some_and(|p| at(k).is_none_or(|w| w <= p));
        for (name, d) in m.iter().filter(|(k, _)| *k != "store" && *k != "usage" && !twice(k)) {
            let (when, size) = doc(d);
            rows.push((name.clone(), when, size));
        }
        for (dev, d) in m.get("usage").and_then(Value::as_object).into_iter().flatten() {
            let (when, size) = doc(d);
            rows.push((format!("usage/{dev}"), when, size));
        }
    }
    if rows.is_empty() {
        out.push_str("  还没有设置
");
    }
    let sizes = health["size"].as_object();
    for (name, n) in sizes.into_iter().flatten().filter(|(k, _)| *k != "prefs") {
        rows.push((name.clone(), String::new(), format!("{} 字节", n.as_u64().unwrap_or(0))));
    }
    if let Some(n) = sizes.and_then(|s| s.get("prefs")).and_then(Value::as_u64) {
        rows.push(("（设置合计）".into(), String::new(), format!("{n} 字节")));
    }
    let w = rows.iter().map(|r| width(&r.0)).max().unwrap_or(0);
    let tw = rows.iter().map(|r| width(&r.1)).max().unwrap_or(0);
    for (name, when, size) in rows {
        let pad = |s: &str, n: usize| format!("{s}{}", " ".repeat(n.saturating_sub(width(s))));
        let line = format!("  {}  {}  {size}", pad(&name, w), pad(&when, tw));
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// Columns on a terminal: a character outside ASCII (Chinese) takes two.
fn width(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

/// A document's `data`, serialized as the service keeps it.
fn data_size(data: &Value) -> usize {
    serde_json::to_vec(data).map_or(0, |b| b.len())
}

/// `YYYY-MM-DD HH:MM:SS` in the local time zone.
#[cfg(unix)]
pub fn local_time(ms: u64) -> String {
    // musl (the JetKVM build) marks `time_t` deprecated ahead of its change to 64 bits; the cast is right either way.
    #[allow(deprecated)]
    let t = (ms / 1000) as libc::time_t;
    // SAFETY: an all-zero `tm` is valid; `localtime_r` only writes into it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for the call; localtime_r is the reentrant variant.
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return utc_time(ms);
    }
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// Elsewhere: UTC, said so.
#[cfg(not(unix))]
pub fn local_time(ms: u64) -> String {
    format!("{} UTC", utc_time(ms))
}

fn utc_time(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Days to a civil date (Howard Hinnant's days_from_civil, inverted).
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", rem / 3600, rem / 60 % 60, rem % 60)
}

/// `GET <url><path>` over HTTP/1.1, one connection: the status and the body as JSON.
async fn get(url: &str, path: &str) -> Result<(u16, Value), String> {
    request("GET", url, path, None).await
}

/// One request over HTTP/1.1, one connection; a `body` goes out as JSON.
pub(crate) async fn request(method: &str, url: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
    let host = url.strip_prefix("http://").ok_or("地址不对")?.trim_end_matches('/');
    let ask = async {
        let mut s = TcpStream::connect(host).await.map_err(|e| e.kind().to_string())?;
        let req = match body {
            None => format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
            Some(b) => {
                let b = b.to_string();
                format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}", b.len())
            }
        };
        s.write_all(req.as_bytes()).await.map_err(|e| e.kind().to_string())?;
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.map_err(|e| e.kind().to_string())?;
        Ok::<_, String>(buf)
    };
    let buf = tokio::time::timeout(WAIT, ask).await.map_err(|_| "超时".to_string())??;
    parse_reply(&buf).ok_or_else(|| "回的不是 HTTP".to_string())
}

/// A whole HTTP/1.1 reply: the status and the body as JSON (null when empty or not JSON).
fn parse_reply(buf: &[u8]) -> Option<(u16, Value)> {
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    let mut body = buf[end + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        body = dechunk(&body)?;
    }
    Some((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

fn dechunk(mut b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let nl = b.windows(2).position(|w| w == b"\r\n")?;
        let size = usize::from_str_radix(std::str::from_utf8(&b[..nl]).ok()?.split(';').next()?.trim(), 16).ok()?;
        b = &b[nl + 2..];
        if size == 0 {
            return Some(out);
        }
        out.extend_from_slice(b.get(..size)?);
        b = b.get(size + 2..)?;
    }
}

/// A canned HTTP server for tests here and in `ctx`.
#[cfg(test)]
pub(crate) mod testsrv {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A server answering each connection with the next canned reply, after reading the whole
    /// request (headers plus Content-Length bytes); the requests are kept.
    pub(crate) async fn serve(replies: Vec<String>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let keep = seen.clone();
        tokio::spawn(async move {
            for reply in replies {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    let n = s.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
                        let len = head.split("content-length: ").nth(1).and_then(|r| r.split("\r\n").next()).and_then(|n| n.trim().parse::<usize>().ok()).unwrap_or(0);
                        if buf.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                keep.lock().unwrap().push(String::from_utf8_lossy(&buf).into_owned());
                s.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        (url, seen)
    }
    pub(crate) fn reply(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len())
    }
    pub(crate) fn ok_json(body: &str) -> String {
        reply("200 OK", body)
    }
    pub(crate) fn no_content() -> String {
        reply("204 No Content", "")
    }
    pub(crate) fn conflict(body: &str) -> String {
        reply("409 Conflict", body)
    }
    pub(crate) fn body_of(req: &str) -> Value {
        serde_json::from_str(req.split("\r\n\r\n").nth(1).unwrap()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::testsrv::*;
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn edit_doc_survives_a_document_at_the_largest_time() {
        let (url, _) = serve(vec![ok_json(r#"{"at":18446744073709551615,"data":null}"#), no_content()]).await;
        assert_eq!(edit_doc(&url, "x", 5, &|d| d).await, Ok(()));
    }

    #[test]
    fn the_table_has_names_times_and_sizes_never_contents() {
        let all = json!({"store":"3f9a0c2e71b4d856",
            "phrases":{"at":1764230000123u64,"data":[{"id":"p1","text":"秘密的话"}]},
            "panes":{"at":1764230002000u64,"data":{"layouts":[]}},
            "usage":{"mac-1":{"at":1764230001000u64,"data":{"p2":{"2026-11-27":4}}}}});
        let health = json!({"name":"rapp-state","size":{"state":120,"prefs":4096,"devices":80,"inputs":123456,"pins":0,"rules":900}});
        let t = table("http://127.0.0.1:8102", &all, &health, &|ms| format!("t{ms}"));
        assert_eq!(
            t,
            "中心服务 http://127.0.0.1:8102，store 3f9a0c2e71b4d856\n\
             \x20 panes         t1764230002000  14 字节\n\
             \x20 phrases       t1764230000123  35 字节\n\
             \x20 usage/mac-1   t1764230001000  23 字节\n\
             \x20 devices                       80 字节\n\
             \x20 inputs                        123456 字节\n\
             \x20 pins                          0 字节\n\
             \x20 rules                         900 字节\n\
             \x20 state                         120 字节\n\
             \x20 （设置合计）                  4096 字节\n"
        );
        assert!(!t.contains("秘密"));
        // The projects' old name is not a second document.
        let names = |all: Value| table("u", &all, &Value::Null, &|_| String::new()).lines().skip(1).map(|l| l.split_whitespace().next().unwrap().to_string()).collect::<Vec<_>>();
        let d = json!({"at":1,"data":1});
        assert_eq!(names(json!({"store":"x","projects":d,"workspace":d})), ["projects"]);
        assert_eq!(names(json!({"store":"x","workspace":d})), ["workspace"]);
        assert_eq!(names(json!({"store":"x","projects":d,"workspace":{"at":2,"data":1}})), ["projects", "workspace"]);
        // An old service: no sizes; an empty one: said so.
        let empty = table("http://localhost:28003", &json!({"store":"x"}), &Value::Null, &|_| String::new());
        assert_eq!(empty, "中心服务 http://localhost:28003，store x\n  还没有设置\n");
    }

    #[test]
    fn utc_times() {
        assert_eq!(utc_time(0), "1970-01-01 00:00:00");
        assert_eq!(utc_time(1_764_633_600_999), "2025-12-02 00:00:00");
        assert_eq!(utc_time(1_772_323_199_000), "2026-02-28 23:59:59");
        assert_eq!(local_time(1_764_633_600_000).len(), if cfg!(unix) { 19 } else { 23 });
    }

    #[tokio::test]
    async fn get_asks_over_one_connection() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let n = s.read(&mut buf).await.unwrap();
            assert!(buf[..n].starts_with(b"GET /prefs/v1/all HTTP/1.1\r\n"));
            s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}").await.unwrap();
        });
        assert_eq!(get(&format!("http://127.0.0.1:{port}"), "/prefs/v1/all").await, Ok((200, json!({}))));
        assert!(get("https://x", "/").await.is_err());
    }

    #[test]
    fn replies_are_read_plain_or_chunked() {
        assert_eq!(parse_reply(b"HTTP/1.1 200 OK\r\ncontent-length: 8\r\n\r\n{\"a\":1}"), Some((200, json!({"a":1}))));
        assert_eq!(parse_reply(b"HTTP/1.1 404 Not Found\r\n\r\n"), Some((404, Value::Null)));
        assert_eq!(parse_reply(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{\"a\r\n4\r\n\":1}\r\n0\r\n\r\n"), Some((200, json!({"a":1}))));
        assert_eq!(parse_reply(b"nope"), None);
    }

    #[tokio::test]
    async fn get_doc_reads_at_and_data() {
        let (url, _seen) = serve(vec![ok_json(r#"{"at":7,"data":{"v":1}}"#)]).await;
        assert_eq!(get_doc(&url, "context").await, Ok((7, json!({"v":1}))));
    }

    #[tokio::test]
    async fn get_doc_refuses_what_is_not_a_document() {
        let (url, _) = serve(vec![ok_json(r#"{"x":1}"#), reply("404 Not Found", r#"{"error":"not found"}"#), reply("500 Oops", "{}")]).await;
        assert!(get_doc(&url, "context").await.is_err());
        let old = get_doc(&url, "context").await.unwrap_err();
        assert!(old == Why::TooOld && old.to_string().contains("太旧"), "{old}");
        assert!(matches!(get_doc(&url, "context").await, Err(Why::Reply(w)) if w.contains("500")));
        assert!(matches!(get_doc("http://127.0.0.1:1", "context").await, Err(Why::Offline(w)) if w.contains("连不上") && w.contains("127.0.0.1:1")));
    }

    #[tokio::test]
    async fn put_doc_sends_base_and_reads_204_and_409() {
        let (url, seen) = serve(vec![no_content(), conflict(r#"{"at":9,"data":{"k":2}}"#)]).await;
        assert_eq!(put_doc(&url, "context", 10, 7, &json!({"k":1})).await, Ok(Put::Done));
        assert_eq!(put_doc(&url, "context", 11, 7, &json!({"k":1})).await, Ok(Put::Stale { at: 9, data: json!({"k":2}) }));
        let first = seen.lock().unwrap()[0].clone();
        assert!(first.starts_with("PUT /prefs/v1/context HTTP/1.1\r\n"));
        assert!(first.contains("Content-Length: "));
        assert!(first.contains("Content-Type: application/json"));
        assert_eq!(body_of(&first), json!({"at":10,"base":7,"data":{"k":1}}));
    }

    #[tokio::test]
    async fn put_doc_other_answers_are_errors_without_contents() {
        let (url, _) = serve(vec![reply("500 Oops", "{}"), conflict("not json"), conflict(r#"{"nope":1}"#)]).await;
        let e = put_doc(&url, "context", 1, 0, &json!({"secret":"s3"})).await.unwrap_err().to_string();
        assert!(e.contains("500") && !e.contains("s3"));
        assert!(put_doc(&url, "context", 1, 0, &json!({})).await.is_err());
        assert!(put_doc(&url, "context", 1, 0, &json!({})).await.is_err());
    }

    #[tokio::test]
    async fn edit_doc_retries_once_on_the_newer_copy() {
        let (url, seen) = serve(vec![
            ok_json(r#"{"at":7,"data":{"v":1,"projects":{}}}"#),
            conflict(r#"{"at":9,"data":{"v":1,"projects":{"other":{"repo":"r2"}}}}"#),
            no_content(),
        ])
        .await;
        let add = |mut d: Value| {
            d["projects"]["mine"] = json!({"repo":"r1"});
            d
        };
        assert_eq!(edit_doc(&url, "context", 20, &add).await, Ok(()));
        let last = seen.lock().unwrap()[2].clone();
        assert_eq!(body_of(&last), json!({"at":20,"base":9,"data":{"v":1,"projects":{"mine":{"repo":"r1"},"other":{"repo":"r2"}}}}));
    }

    #[tokio::test]
    async fn edit_doc_gives_up_after_two_conflicts() {
        let (url, _) = serve(vec![ok_json(r#"{"at":1,"data":null}"#), conflict(r#"{"at":2,"data":null}"#), conflict(r#"{"at":3,"data":null}"#)]).await;
        assert!(edit_doc(&url, "context", 20, &|d| d).await.is_err());
    }

    #[tokio::test]
    async fn edit_doc_never_writes_an_at_not_after_the_base() {
        // This device's clock (5) is behind the stored at (7): write 8.
        let (url, seen) = serve(vec![ok_json(r#"{"at":7,"data":null}"#), no_content()]).await;
        assert_eq!(edit_doc(&url, "context", 5, &|d| d).await, Ok(()));
        assert_eq!(body_of(&seen.lock().unwrap()[1])["at"], json!(8));
    }
}
