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
        for (name, d) in m.iter().filter(|(k, _)| *k != "store" && *k != "usage") {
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
    let host = url.strip_prefix("http://").ok_or("地址不对")?.trim_end_matches('/');
    let ask = async {
        let mut s = TcpStream::connect(host).await.map_err(|e| e.kind().to_string())?;
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
}
