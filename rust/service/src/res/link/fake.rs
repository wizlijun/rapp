//! A Worker for tests (this crate's and testkit's), on 127.0.0.1 with minimal HTTP/1.1. It does what the real one does
//! for `/publish` and `/upload`, unless the next answer was scripted with `next`.

use rand::Rng;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// What one request carried.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub path: String,
    pub auth: String,
    pub edit_token: String,
    pub expires_in: Option<u64>,
    pub filename: Option<String>,
    pub content_type: String,
    pub body: Vec<u8>,
}

#[derive(Default)]
struct State {
    seen: Vec<Seen>,
    script: VecDeque<(u16, String)>,
    pages: HashMap<String, String>,
}

pub struct FakeWorker {
    pub base: String,
    state: Arc<Mutex<State>>,
    task: JoinHandle<()>,
}

impl Drop for FakeWorker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

const MIMES: [(&str, &str); 11] = [
    ("image/jpeg", "jpg"),
    ("image/png", "png"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
    ("image/svg+xml", "svg"),
    ("image/avif", "avif"),
    ("image/heic", "heic"),
    ("image/heif", "heif"),
    ("video/mp4", "mp4"),
    ("video/webm", "webm"),
    ("video/quicktime", "mov"),
];

impl FakeWorker {
    pub async fn start(key: &str) -> FakeWorker {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let (st, key, b) = (state.clone(), key.to_string(), base.clone());
        let task = tokio::spawn(async move {
            while let Ok((sock, _)) = listener.accept().await {
                let (st, key, b) = (st.clone(), key.clone(), b.clone());
                tokio::spawn(async move {
                    let _ = serve(sock, &st, &key, &b).await;
                });
            }
        });
        FakeWorker { base, state, task }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.state.lock().unwrap().seen.clone()
    }

    /// The next request is answered with this, whatever it is.
    pub fn next(&self, status: u16, body: &str) {
        self.state.lock().unwrap().script.push_back((status, body.to_string()));
    }
}

async fn serve(mut sock: TcpStream, st: &Mutex<State>, key: &str, base: &str) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = sock.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let path = lines.next().unwrap_or("").split(' ').nth(1).unwrap_or("").to_string();
    let header = |name: &str| {
        lines.clone().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    let len: usize = header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = sock.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    let seen = Seen {
        path: path.clone(),
        auth: header("authorization").unwrap_or_default(),
        edit_token: header("x-edit-token").unwrap_or_default(),
        expires_in: header("x-expires-in").and_then(|v| v.parse().ok()),
        filename: header("x-filename"),
        content_type: header("content-type").unwrap_or_default(),
        body,
    };
    let (status, reply) = {
        let mut s = st.lock().unwrap();
        s.seen.push(seen.clone());
        match s.script.pop_front() {
            Some(x) => x,
            None => act(&mut s.pages, &seen, key, base),
        }
    };
    let text = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
    sock.write_all(text.as_bytes()).await?;
    sock.shutdown().await
}

fn act(pages: &mut HashMap<String, String>, seen: &Seen, key: &str, base: &str) -> (u16, String) {
    if seen.path != "/publish" && seen.path != "/upload" {
        return (404, "not found".into());
    }
    if seen.auth != format!("Bearer {key}") {
        return (401, "Unauthorized".into());
    }
    if seen.path == "/publish" {
        let v: Value = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
        let (Some(slug), Some(token)) = (v["slug"].as_str(), v["edit_token"].as_str()) else {
            return (400, r#"{"error":"bad_slug"}"#.into());
        };
        if pages.get(slug).is_some_and(|t| t != token) {
            return (409, r#"{"error":"slug_conflict"}"#.into());
        }
        pages.insert(slug.to_string(), token.to_string());
        return (200, json!({"slug": slug, "edit_token": token, "url": format!("{base}/{slug}")}).to_string());
    }
    let Some((_, ext)) = MIMES.iter().find(|(m, _)| *m == seen.content_type) else {
        return (415, r#"{"error":"unsupported_media_type"}"#.into());
    };
    let mut rng = rand::rng();
    let id: String = (0..12).map(|_| b"abcdefghijklmnopqrstuvwxyz0123456789"[rng.random_range(0..36)] as char).collect();
    let reply = json!({
        "id": id,
        "ext": ext,
        "url": format!("{base}/f/{id}.{ext}"),
        "edit_token": seen.edit_token,
        "expires_at": null,
        "size_bytes": seen.body.len(),
    });
    (200, reply.to_string())
}
