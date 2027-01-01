//! `rapp speak <谁> -- <话>` (rapp-speak spec 2026-12-30): one line in a Host's voice. It asks the virtual network's LLM
//! gateway (`local/llm.json`, written by the app's settings) for `tts-lite` and streams the WAV that comes back to stdout,
//! piece by piece, or writes it whole to `--out`. It plays nothing.
//!
//! What must not go wrong (§1.3): the words are never logged or audited (A1: nothing here writes a file but `--out`, and
//! the service is asked only `risk_check` and `chat_ls`); the key goes only into the request's header and is cut out of
//! every message (A2); every wait has an end (A3); only the gateway in `llm.json` is asked (A4): no option or environment
//! variable names another, no redirect is followed, no proxy is used.

use crate::ipc;
use crate::say::plain;
use serde_json::{json, Value};
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{timeout, timeout_at, Instant};

/// R3.2.
pub const MAX_CHARS: usize = 2000;
/// §9.5: always the light one.
pub const MODEL: &str = "tts-lite";
const LLM_FILE: &str = "llm.json";
const SPEECH: &str = "/v1/audio/speech";
const MODELS: &str = "/v1/models";
/// A streamed WAV's header (tts spec R6.1): what comes after it is the first sound.
pub const WAV_HEAD: u64 = 44;
const HEAD_MAX: usize = 16 << 10;
const ERROR_MAX: usize = 64 << 10;
const AUDIO_MAX: usize = 64 << 20;
const STDIN_MAX: u64 = 1 << 20;
/// How long `chat_ls` may take to name the Hosts.
const LIST_WAIT: Duration = Duration::from_secs(10);

const NO_WHO: &str = "要写谁说：设备号、设备名或 Host 的名字";
const NO_TEXT: &str = "要写说什么：写在 -- 后面，或者写 - 从标准输入读";

/// Where the words come from.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Text {
    Words(String),
    Stdin,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum What {
    Say { who: String, text: Text, out: Option<PathBuf>, json: bool },
    Check { json: bool },
}

/// `rest` is what comes after `speak` (§3).
pub fn parse(rest: &[String]) -> Result<What, String> {
    if rest.first().is_some_and(|a| a == "check") {
        let mut json = false;
        for a in &rest[1..] {
            match a.as_str() {
                "--json" => json = true,
                o if o.starts_with('-') => return Err(format!("不认识的选项：{o}")),
                o => return Err(format!("多写了：{o}")),
            }
        }
        return Ok(What::Check { json });
    }
    let (mut who, mut words, mut stdin, mut out, mut json, mut dashes) = (None::<String>, Vec::<&str>::new(), false, None, false, false);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        if dashes {
            words.push(a);
            continue;
        }
        match a.as_str() {
            "--" => dashes = true,
            "--json" => json = true,
            "--out" => out = Some(PathBuf::from(it.next().filter(|v| !v.is_empty() && !v.starts_with('-')).ok_or("--out 后面要写文件")?)),
            "-" if who.is_none() => return Err(NO_WHO.into()),
            "-" => stdin = true,
            o if o.starts_with('-') => return Err(format!("不认识的选项：{o}")),
            o if who.is_none() => who = Some(o.to_string()),
            o => words.push(o),
        }
    }
    let who = who.filter(|w| !w.trim().is_empty()).ok_or(NO_WHO)?;
    let text = match (stdin, words.is_empty()) {
        (true, false) => return Err("写了 - 就从标准输入读，不要再写话".into()),
        (true, true) => Text::Stdin,
        (false, true) => return Err(NO_TEXT.into()),
        (false, false) => Text::Words(checked_text(&words.join(" "))?),
    };
    Ok(What::Say { who, text, out, json })
}

/// The words as sent: trimmed, 1 to 2000 characters (R3.2).
pub fn checked_text(s: &str) -> Result<String, String> {
    let t = s.trim();
    let n = t.chars().count();
    if n == 0 {
        return Err("要说的话是空的".into());
    }
    if n > MAX_CHARS {
        return Err(format!("一次最多 {MAX_CHARS} 个字（这次 {n} 个）"));
    }
    Ok(t.to_string())
}

// ---------- the gateway's address (F1, V3) ----------

/// The gateway as `llm.json` names it. Debug leaves the key out (A2).
#[derive(Clone, PartialEq, Eq)]
pub struct Gateway {
    pub host: String,
    pub port: u16,
    /// A path the gateway sits under, "" or starting with `/`, no `/` at the end.
    pub prefix: String,
    key: String,
}

impl std::fmt::Debug for Gateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Gateway({}{})", self.addr(), self.prefix)
    }
}

impl Gateway {
    /// `host:port`, as messages and the Host header give it.
    pub fn addr(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }
}

/// What `llm.json` gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    Ok(Gateway),
    /// No file: not set up.
    Missing,
    /// Not JSON, no url or key, or not a URL.
    Bad,
    /// An `https://` address: this version speaks plain HTTP only.
    Https,
    /// There and not readable: a sandbox.
    Unreadable,
}

/// `url` and `key` as `gui/lib/llm_api.dart` reads them (trimmed; no scheme is `http://`; slashes at the end go).
pub fn gateway_of(url: &str, key: &str) -> Loaded {
    let key = key.trim();
    let mut t = url.trim().to_string();
    if t.is_empty() || key.is_empty() || key.chars().any(char::is_control) {
        return Loaded::Bad;
    }
    if !t.contains("://") {
        t = format!("http://{t}");
    }
    while t.ends_with('/') {
        t.pop();
    }
    let Some((scheme, rest)) = t.split_once("://") else { return Loaded::Bad };
    match scheme.to_ascii_lowercase().as_str() {
        "http" => {}
        "https" => return Loaded::Https,
        _ => return Loaded::Bad,
    }
    if rest.contains(['?', '#', '@', ' ']) || rest.chars().any(char::is_control) {
        return Loaded::Bad;
    }
    let (auth, prefix) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (host, port) = match auth.strip_prefix('[') {
        Some(r) => match r.split_once(']') {
            Some((h, "")) => (h, None),
            Some((h, p)) => match p.strip_prefix(':') {
                Some(p) => (h, Some(p)),
                None => return Loaded::Bad,
            },
            None => return Loaded::Bad,
        },
        None => match auth.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (auth, None),
        },
    };
    let port = match port.map(str::parse::<u16>) {
        None => 80,
        Some(Ok(p)) if p != 0 => p,
        Some(_) => return Loaded::Bad,
    };
    if host.is_empty() {
        return Loaded::Bad;
    }
    Loaded::Ok(Gateway { host: host.into(), port, prefix: prefix.into(), key: key.into() })
}

/// `<local>/llm.json` (V3: `{"url": …, "key": …}`). Only this file says where the gateway is (R3.13).
pub fn load(local: &Path) -> Loaded {
    match std::fs::read(local.join(LLM_FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Loaded::Missing,
        Err(_) => Loaded::Unreadable,
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(v) if v.is_object() => gateway_of(v["url"].as_str().unwrap_or(""), v["key"].as_str().unwrap_or("")),
            _ => Loaded::Bad,
        },
    }
}

/// The gateway, or why there is none (R3.10).
pub fn gateway(l: Loaded) -> Result<Gateway, Fail> {
    match l {
        Loaded::Ok(g) => Ok(g),
        Loaded::Missing | Loaded::Bad => Err(said("no_gateway", None)),
        Loaded::Https => Err(fail("no_gateway", "大模型网关的接入点是 https 的；rapp speak 这一版只连 http://（rapp share 分享来的网关就是 http）。")),
        Loaded::Unreadable => Err(said("sandbox", None)),
    }
}

// ---------- the request (R3.3) ----------

/// The body of `POST /v1/audio/speech`: `voice` is always a device id (R3.1).
pub fn speech_body(text: &str, voice: &str) -> String {
    json!({"model": MODEL, "input": text, "voice": voice, "response_format": "wav", "stream": true}).to_string()
}

/// One HTTP/1.1 request on its own connection; the key only in `Authorization` (R3.12).
pub fn request(g: &Gateway, method: &str, path: &str, body: Option<&str>) -> Vec<u8> {
    let mut r = format!("{method} {}{path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n", g.prefix, g.addr(), g.key);
    match body {
        Some(b) => r.push_str(&format!("Content-Type: application/json\r\nAccept: audio/wav\r\nContent-Length: {}\r\n\r\n{b}", b.len())),
        None => r.push_str("\r\n"),
    }
    r.into_bytes()
}

// ---------- failures (R3.10) ----------

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Fail {
    pub code: String,
    pub message: String,
}

fn fail(code: &str, message: impl Into<String>) -> Fail {
    Fail { code: code.into(), message: message.into() }
}

/// rapp's own failures, in R3.10's words; `g` for the address.
pub fn said(code: &str, g: Option<&Gateway>) -> Fail {
    let m = match code {
        "no_gateway" => "还没填大模型网关的接入点。在 rApp 的设置里填上地址和 key。".into(),
        "gateway_unreachable" => format!("连不上大模型网关（{}）。", g.map(Gateway::addr).unwrap_or_default()),
        "gateway_auth" => "大模型网关不认这把 key。".into(),
        "no_tts" => format!("大模型网关里没有配 {MODEL}。"),
        "timeout" => "20 秒没有声音，放弃了。".into(),
        "sandbox" => "这个终端读不了网关的设置（可能在沙箱里）。".into(),
        "bad_audio" => "大模型网关回的不是 WAV 声音。".into(),
        "cut" => return fail("gateway_error", "大模型网关的回答断在半中间。"),
        "stdout_closed" => "标准输出关了，停下了。".into(),
        c => format!("没说成（{c}）。"),
    };
    fail(code, m)
}

/// `s` on one line, without the key in it (A2).
pub fn scrub(s: &str, key: &str) -> String {
    let s = if key.is_empty() { s.to_string() } else { s.replace(key, "…") };
    plain(&s.replace(['\n', '\r'], " ")).trim().to_string()
}

/// What a refusal from the gateway, or from the speech service behind it (tts spec §11), comes to.
pub fn refusal(status: u16, body: &[u8], key: &str) -> Fail {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let code = v["error"]["code"].as_str().unwrap_or("");
    let msg = v["error"]["message"].as_str().map(|m| scrub(m, key)).filter(|m| !m.is_empty());
    match (status, code) {
        (_, "invalid_api_key") | (401, "") => said("gateway_auth", None),
        (_, "model_not_found") => said("no_tts", None),
        (_, c) if c.starts_with("E-") => {
            let c = scrub(c, key);
            let m = msg.unwrap_or_else(|| format!("合成服务没有说成（{c}）。"));
            fail(&c, m)
        }
        (_, c) if !c.is_empty() => {
            let c = scrub(c, key);
            let m = format!("大模型网关说：{}", msg.unwrap_or_else(|| c.clone()));
            fail(&c, m)
        }
        _ => fail("gateway_error", format!("大模型网关回了 HTTP {status}。")),
    }
}

// ---------- HTTP/1.1, as little as is needed ----------

/// A chunked body, decoded as it arrives: what a piece holds goes out at once, not when its chunk is whole.
#[derive(Default)]
pub struct Chunked {
    line: Vec<u8>,
    left: u64,
    st: St,
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum St {
    #[default]
    Size,
    Data,
    DataEnd,
    Trailer,
    Done,
}

impl Chunked {
    /// Adds what `input` holds of the body to `out`; Err when it is not chunked at all.
    #[allow(clippy::result_unit_err)]
    pub fn feed(&mut self, mut input: &[u8], out: &mut Vec<u8>) -> Result<(), ()> {
        while !input.is_empty() {
            match self.st {
                St::Done => return Ok(()),
                St::Data => {
                    let n = usize::try_from(self.left).unwrap_or(usize::MAX).min(input.len());
                    out.extend_from_slice(&input[..n]);
                    input = &input[n..];
                    self.left -= n as u64;
                    if self.left == 0 {
                        self.st = St::DataEnd;
                    }
                }
                St::Size | St::DataEnd | St::Trailer => {
                    let b = input[0];
                    input = &input[1..];
                    if b != b'\n' {
                        if self.line.len() >= 1024 {
                            return Err(());
                        }
                        self.line.push(b);
                        continue;
                    }
                    let raw = std::mem::take(&mut self.line);
                    let line: &[u8] = raw.strip_suffix(b"\r").unwrap_or(&raw);
                    match self.st {
                        St::DataEnd if line.is_empty() => self.st = St::Size,
                        St::DataEnd => return Err(()),
                        St::Size => {
                            let hex = line.split(|&c| c == b';').next().unwrap_or_default();
                            let n = std::str::from_utf8(hex).ok().and_then(|s| u64::from_str_radix(s.trim(), 16).ok()).ok_or(())?;
                            if n == 0 {
                                self.st = St::Trailer;
                            } else {
                                self.left = n;
                                self.st = St::Data;
                            }
                        }
                        _ if line.is_empty() => self.st = St::Done,
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }

    pub fn done(&self) -> bool {
        self.st == St::Done
    }
}

enum Framing {
    Length(u64),
    Chunked(Chunked),
    /// Neither a length nor chunks: the end is the connection closing, which a cut looks the same as.
    Close,
}

/// How a body was cut short.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Cut {
    /// The connection closed before the body's end.
    Closed,
    /// The connection was reset (or failed some other way).
    Reset,
    /// The chunks stopped making sense.
    Garbled,
}

impl Cut {
    fn words(self) -> &'static str {
        match self {
            Cut::Closed => "连接被关掉了",
            Cut::Reset => "连接被重置了",
            Cut::Garbled => "回答的分块乱了",
        }
    }
}

/// An answer whose head is in; its body is read piece by piece.
pub struct Reply {
    pub status: u16,
    pub content_type: String,
    tcp: TcpStream,
    pending: Vec<u8>,
    framing: Framing,
    ended: bool,
}

/// Connects to the gateway (straight, no proxy), sends `req` and reads the answer's head. No redirect is followed.
async fn open(g: &Gateway, req: &[u8]) -> Result<Reply, Fail> {
    let mut tcp = TcpStream::connect((g.host.as_str(), g.port)).await.map_err(|_| said("gateway_unreachable", Some(g)))?;
    let _ = tcp.set_nodelay(true);
    tcp.write_all(req).await.map_err(|_| said("gateway_unreachable", Some(g)))?;
    let mut buf = Vec::new();
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > HEAD_MAX {
            return Err(fail("gateway_error", "大模型网关回的不是 HTTP。"));
        }
        let mut b = [0u8; 4096];
        match tcp.read(&mut b).await {
            Ok(0) | Err(_) => return Err(fail("gateway_error", "大模型网关没有回答就断开了。")),
            Ok(n) => buf.extend_from_slice(&b[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .filter(|l| l.starts_with("HTTP/1."))
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| fail("gateway_error", "大模型网关回的不是 HTTP。"))?;
    let (mut content_type, mut framing) = (String::new(), Framing::Close);
    let mut chunked = false;
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "content-type" => content_type = v.to_ascii_lowercase(),
            "transfer-encoding" if v.to_ascii_lowercase().contains("chunked") => chunked = true,
            "content-length" => {
                if let Ok(n) = v.parse::<u64>() {
                    framing = Framing::Length(n);
                }
            }
            _ => {}
        }
    }
    if chunked {
        framing = Framing::Chunked(Chunked::default());
    }
    Ok(Reply { status, content_type, tcp, pending: buf[end + 4..].to_vec(), framing, ended: false })
}

impl Reply {
    fn done(&self) -> bool {
        match &self.framing {
            Framing::Length(n) => *n == 0,
            Framing::Chunked(c) => c.done(),
            Framing::Close => self.ended,
        }
    }

    /// The next bytes of the body as they come; None at its end. A body cut short is a failure, and how it was cut.
    pub async fn piece(&mut self) -> Result<Option<Vec<u8>>, Cut> {
        loop {
            let input = if !self.pending.is_empty() {
                std::mem::take(&mut self.pending)
            } else {
                if self.done() {
                    return Ok(None);
                }
                let mut b = vec![0u8; 16 << 10];
                let n = self.tcp.read(&mut b).await.map_err(|_| Cut::Reset)?;
                if n == 0 {
                    if matches!(self.framing, Framing::Close) {
                        self.ended = true;
                        return Ok(None);
                    }
                    return Err(Cut::Closed);
                }
                b.truncate(n);
                b
            };
            let mut out = Vec::new();
            match &mut self.framing {
                Framing::Length(left) => {
                    let n = usize::try_from(*left).unwrap_or(usize::MAX).min(input.len());
                    out.extend_from_slice(&input[..n]);
                    *left -= n as u64;
                }
                Framing::Chunked(c) => c.feed(&input, &mut out).map_err(|_| Cut::Garbled)?,
                Framing::Close => out = input,
            }
            if !out.is_empty() {
                return Ok(Some(out));
            }
        }
    }

    /// The whole body, at most `cap` bytes of it.
    async fn all(&mut self, cap: usize) -> Result<Vec<u8>, Fail> {
        let mut all = Vec::new();
        while let Some(p) = self.piece().await.map_err(|_| said("cut", None))? {
            all.extend_from_slice(&p);
            if all.len() >= cap {
                all.truncate(cap);
                break;
            }
        }
        Ok(all)
    }
}

// ---------- speaking ----------

/// The waits (R3.7, §10): to the first sound, between pieces after it, and in all.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub first: Duration,
    pub stall: Duration,
    pub total: Duration,
}

impl Limits {
    pub const SPEAK: Limits = Limits { first: Duration::from_secs(20), stall: Duration::from_secs(20), total: Duration::from_secs(120) };
}

/// Where the sound goes. `Ok(false)`: enough, hang up.
pub trait Sink {
    fn put(&mut self, piece: &[u8]) -> Result<bool, Fail>;
}

/// Straight to stdout, flushed piece by piece (R3.4).
pub struct Stdout;

impl Sink for Stdout {
    fn put(&mut self, piece: &[u8]) -> Result<bool, Fail> {
        let mut o = std::io::stdout().lock();
        o.write_all(piece).and_then(|_| o.flush()).map_err(|_| said("stdout_closed", None))?;
        Ok(true)
    }
}

/// All of it, for `--out`.
#[derive(Default)]
pub struct Keep(pub Vec<u8>);

impl Sink for Keep {
    fn put(&mut self, piece: &[u8]) -> Result<bool, Fail> {
        if self.0.len() + piece.len() > AUDIO_MAX {
            return Err(fail("bad_audio", "声音超过了 64 MB，放弃了。"));
        }
        self.0.extend_from_slice(piece);
        Ok(true)
    }
}

/// How it went.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Got {
    pub ms_first: u64,
    pub ms_total: u64,
    pub bytes: u64,
}

fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// Asks the gateway to say `body` and gives the sound to `sink` as it comes. Dropped (stdout closed, a signal, a
/// timeout), the connection closes and the gateway gives up the synthesis (F4).
pub async fn fetch(g: &Gateway, body: &str, limits: Limits, sink: &mut dyn Sink) -> Result<Got, Fail> {
    let start = Instant::now();
    let (first_by, total_by) = (start + limits.first, start + limits.total);
    let late = |what: u8| match what {
        0 => fail("timeout", format!("{} 秒没有声音，放弃了。", limits.first.as_secs())),
        1 => fail("timeout", format!("{} 秒没有新的声音，放弃了。", limits.stall.as_secs())),
        _ => fail("timeout", format!("{} 秒还没说完，放弃了。", limits.total.as_secs())),
    };
    let req = request(g, "POST", SPEECH, Some(body));
    let mut r = timeout_at(first_by.min(total_by), open(g, &req)).await.map_err(|_| late(0))??;
    if r.status != 200 || r.content_type.contains("json") {
        let b = timeout_at(first_by.min(total_by), r.all(ERROR_MAX)).await.ok().and_then(Result::ok).unwrap_or_default();
        return Err(if r.status == 200 { said("bad_audio", None) } else { refusal(r.status, &b, g.key()) });
    }
    // Its end could not be told from a cut (speak-empty): rapp-llm always sends chunks, so this is some other server.
    if matches!(r.framing, Framing::Close) {
        return Err(fail("gateway_error", "大模型网关回的声音没写长度也没分块，听不出说完了没有。"));
    }
    let (mut first, mut bytes, mut wav, mut enough) = (None::<Duration>, 0u64, Wav::default(), false);
    loop {
        let (by, what) = match first {
            None if first_by <= total_by => (first_by, 0),
            Some(_) if Instant::now() + limits.stall <= total_by => (Instant::now() + limits.stall, 1),
            _ => (total_by, 2),
        };
        let p = match timeout_at(by, r.piece()).await.map_err(|_| late(what))? {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(cut) => return Err(wav.cut(cut)),
        };
        bytes += p.len() as u64;
        let out = wav.take(&p)?;
        if first.is_none() && wav.sound > 0 {
            first = Some(start.elapsed());
        }
        if !out.is_empty() && !sink.put(&out)? {
            enough = true;
            break;
        }
    }
    // Hung up on purpose (check has its first sound): what did not come was not asked for.
    if !enough {
        wav.whole()?;
    }
    let first = first.ok_or_else(|| fail("bad_audio", "大模型网关回了空的声音。"))?;
    Ok(Got { ms_first: ms(first), ms_total: ms(start.elapsed()), bytes })
}

/// The sound as it comes (speak-empty): nothing goes on until the WAV header is whole and right, so a stream that is not a WAV,
/// or that breaks inside its header, leaves nothing on stdout; then every piece as it is. At the end it says whether all came.
#[derive(Default)]
pub struct Wav {
    /// The bytes of a header not yet whole.
    held: Vec<u8>,
    fmt: Option<crate::speak_wav::Fmt>,
    /// Bytes of samples so far.
    pub sound: u64,
}

impl Wav {
    /// What of `piece` may go on now.
    pub fn take(&mut self, piece: &[u8]) -> Result<Vec<u8>, Fail> {
        if self.fmt.is_some() {
            self.sound += piece.len() as u64;
            return Ok(piece.to_vec());
        }
        self.held.extend_from_slice(piece);
        match crate::speak_wav::head(&self.held) {
            crate::speak_wav::Head::More => Ok(Vec::new()),
            crate::speak_wav::Head::Bad => Err(said("bad_audio", None)),
            crate::speak_wav::Head::Ok(f, start, _) => {
                self.fmt = Some(f);
                self.sound = (self.held.len() - start) as u64;
                Ok(std::mem::take(&mut self.held))
            }
        }
    }

    /// "收到 … 的声音", to a tenth of a second.
    fn got(&self) -> String {
        let per_s = self.fmt.map_or(0, |f| u64::from(f.sample_rate) * f.block() as u64);
        let tenths = (self.sound * 10).checked_div(per_s).unwrap_or(0);
        if tenths == 0 {
            "收到不到 0.1 秒的声音".into()
        } else {
            format!("收到 {}.{} 秒的声音", tenths / 10, tenths % 10)
        }
    }

    /// The body ended as the gateway meant it to: was that a whole sound?
    pub fn whole(&self) -> Result<(), Fail> {
        match self.fmt {
            None if self.held.is_empty() => Err(fail("bad_audio", "大模型网关回了空的声音。")),
            None => Err(fail("bad_audio", format!("大模型网关回的声音不完整：WAV 文件头只有 {} 字节。", self.held.len()))),
            Some(_) if self.sound == 0 => Err(fail("bad_audio", "大模型网关回了空的声音：只有 WAV 文件头。")),
            Some(f) if !self.sound.is_multiple_of(f.block() as u64) => {
                Err(fail("gateway_error", format!("大模型网关的回答断在半中间：{}，最后一个采样只有一半。", self.got())))
            }
            Some(_) => Ok(()),
        }
    }

    /// The body was cut: where, and how.
    pub fn cut(&self, how: Cut) -> Fail {
        match self.fmt {
            None => fail("gateway_error", format!("大模型网关的回答断在 WAV 文件头里：收到 {} 字节后，{}。", self.held.len(), how.words())),
            Some(_) => fail("gateway_error", format!("大模型网关的回答断在半中间：{}后，{}。", self.got(), how.words())),
        }
    }
}

/// The models the gateway has (`GET /v1/models`), for `check` (§5 rows 2 and 3).
pub async fn models(g: &Gateway, wait: Duration) -> Result<Vec<String>, Fail> {
    let asked = async {
        let mut r = open(g, &request(g, "GET", MODELS, None)).await?;
        let b = r.all(ERROR_MAX * 16).await?;
        if r.status != 200 {
            return Err(refusal(r.status, &b, g.key()));
        }
        let v: Value = serde_json::from_slice(&b).map_err(|_| fail("gateway_error", "大模型网关回的模型清单看不懂。"))?;
        Ok(v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(String::from)).collect())
    };
    timeout(wait, asked).await.map_err(|_| fail("timeout", format!("大模型网关 {} 秒没有回答。", wait.as_secs())))?
}

// ---------- 谁 (R3.1) ----------

/// A device id is digits; it goes as it is, without asking the service.
pub fn is_device_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())
}

/// The Hosts `chat_ls` names, each as `rapp mcp` gives them.
pub async fn hosts() -> Result<Vec<Value>, Fail> {
    match ipc::ask(json!({"cmd": "chat_ls"}), LIST_WAIT).await {
        Ok(Some(r)) if r["ok"] == true => Ok(r["hosts"].as_array().into_iter().flatten().map(crate::mcp::host_of).collect()),
        Ok(Some(r)) => Err(fail("no_service", format!("本机的 rApp 服务没有列出 Host（{}）。", plain(r["error"].as_str().unwrap_or(""))))),
        _ => Err(fail("no_service", "本机的 rApp 服务没有在运行。")),
    }
}

/// The device id of the Host `who` names among `hosts` (F6: device id, then its name or its device's).
pub fn voice_among(hosts: &[Value], who: &str) -> Result<String, Fail> {
    match crate::mcp::pick(hosts, Some(who)) {
        Ok(h) => h["device"].as_str().map(String::from).ok_or_else(|| fail("no_host", "这位 Host 没有设备号。")),
        Err((code, line)) if code == "ambiguous" => Err(fail("ambiguous", line)),
        Err(_) => Err(fail("no_host", format!("不认识「{}」：用 rapp chat ls 看有哪几位，写设备号或名字。", plain(who)))),
    }
}

async fn voice_of(who: &str) -> Result<String, Fail> {
    if is_device_id(who) {
        return Ok(who.into());
    }
    let hosts = hosts().await.map_err(|f| fail(&f.code, format!("{}认不出「{}」，写设备号。", f.message, plain(who))))?;
    voice_among(&hosts, who)
}

// ---------- the command ----------

fn read_stdin() -> Result<String, String> {
    let mut b = Vec::new();
    std::io::stdin().take(STDIN_MAX + 1).read_to_end(&mut b).map_err(|_| "标准输入读不了".to_string())?;
    if b.len() as u64 > STDIN_MAX {
        return Err(format!("一次最多 {MAX_CHARS} 个字"));
    }
    checked_text(&String::from_utf8(b).map_err(|_| "标准输入不是 UTF-8 文字".to_string())?)
}

/// Writes `bytes` to `out` whole: a temporary file beside it, then renamed; none left when it fails.
pub fn write_whole(out: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let abs = std::path::absolute(out)?;
    let name = abs.file_name().ok_or_else(|| std::io::Error::other("不是文件"))?.to_string_lossy().into_owned();
    let tmp = abs.with_file_name(format!(".{name}.rapp-speak-{}.tmp", std::process::id()));
    let done = std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &abs));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map(|_| abs)
}

/// How a failure is told (R3.10 and its note): `Plain` one line for a person on stderr; `--json` with `--out` (`JsonOut`)
/// that line and the object on stdout; `--json` while the sound goes to stdout (`JsonErr`) the object alone, as one line on
/// stderr, so stdout never has anything but WAV.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Report {
    Plain,
    JsonOut,
    JsonErr,
}

impl Report {
    pub fn of(json: bool, out: bool) -> Report {
        match (json, out) {
            (false, _) => Report::Plain,
            (true, true) => Report::JsonOut,
            (true, false) => Report::JsonErr,
        }
    }
}

/// What a failure puts on stdout and on stderr.
pub fn failure_lines(f: &Fail, how: Report) -> (Option<String>, String) {
    let obj = json!({"ok": false, "error": f.code, "message": f.message}).to_string();
    match how {
        Report::Plain => (None, f.message.clone()),
        Report::JsonOut => (Some(obj), f.message.clone()),
        Report::JsonErr => (None, obj),
    }
}

/// A failure told as `how` says; 2 for usage, else 1 (R3.9).
fn end(f: &Fail, how: Report) -> ! {
    let (out, err) = failure_lines(f, how);
    eprintln!("{err}");
    if let Some(o) = out {
        println!("{o}");
        let _ = std::io::stdout().flush();
    }
    std::process::exit(if f.code == "usage" { 2 } else { 1 })
}

/// A usage error from `args::parse` for `rapp speak …`, told as the rest of the command's failures (exit 2).
pub fn bad_usage(rest: &[String], line: &str) -> ! {
    let before: Vec<&String> = rest.iter().take_while(|a| *a != "--").collect();
    let how = if before.first().is_some_and(|a| *a == "check") {
        if before.iter().any(|a| *a == "--json") { Report::JsonOut } else { Report::Plain }
    } else {
        Report::of(before.iter().any(|a| *a == "--json"), before.iter().any(|a| *a == "--out"))
    };
    end(&fail("usage", line), how)
}

/// R3.11: with `RAPP_SPEAK_DEBUG=1`, one line on stderr: whose voice, how many characters, how long, how it ended. No words.
pub fn debug_line(voice: &str, chars: usize, got: Option<&Got>, result: &str) -> String {
    let (f, t) = got.map(|g| (g.ms_first.to_string(), g.ms_total.to_string())).unwrap_or_else(|| ("-".into(), "-".into()));
    format!("rapp speak: voice={} chars={chars} ms_first={f} ms_total={t} result={result}", plain(voice))
}

struct Done {
    got: Got,
    file: Option<(PathBuf, u32, usize)>,
}

async fn speak(voice: &str, text: &str, out: Option<&Path>, g: &Gateway) -> Result<Done, Fail> {
    let body = speech_body(text, voice);
    let Some(out) = out else {
        let got = fetch(g, &body, Limits::SPEAK, &mut Stdout).await?;
        return Ok(Done { got, file: None });
    };
    let mut keep = Keep::default();
    let got = fetch(g, &body, Limits::SPEAK, &mut keep).await?;
    let (wav, fmt) = crate::speak_wav::finish(&keep.0).map_err(|_| said("bad_audio", None))?;
    let path = write_whole(out, &wav).map_err(|e| fail("write_failed", format!("写不了 {}：{e}", out.display())))?;
    Ok(Done { got, file: Some((path, fmt.sample_rate, wav.len())) })
}

async fn say(who: String, text: Text, out: Option<PathBuf>, json_out: bool) -> ! {
    let how = Report::of(json_out, out.is_some());
    // A card marked 外部风险 ends here with 6, before anything is asked of the gateway (R4.1).
    ipc::risk_check().await;
    if out.is_none() && std::io::stdout().is_terminal() {
        end(&fail("usage", "标准输出是终端：用 --out 写成文件，或者接到放声音的程序上"), how);
    }
    let text = match text {
        Text::Words(t) => t,
        Text::Stdin => read_stdin().unwrap_or_else(|e| end(&fail("usage", e), how)),
    };
    let debug = std::env::var("RAPP_SPEAK_DEBUG").is_ok_and(|v| v == "1");
    // speak-clean (峻哥（owner）01-01): only what is read goes to the voice; with nothing left, nothing is said (no
    // failure, no sound, the gateway not asked). Every round table on a computer says a line through here.
    let text = rapp_net::spoken::clean(&text);
    if text.is_empty() {
        if debug {
            eprintln!("{}", debug_line(&who, 0, None, "empty"));
        }
        if json_out && out.is_some() {
            println!("{}", json!({"ok": true, "file": null, "empty": true}));
        }
        let _ = std::io::stdout().flush();
        std::process::exit(0)
    }
    let chars = text.chars().count();
    let mut voice = who.clone();
    let done = async {
        let g = gateway(load(&ipc::local_dir()))?;
        voice = voice_of(&who).await?;
        speak(&voice, &text, out.as_deref(), &g).await
    }
    .await;
    if debug {
        let result = done.as_ref().map(|_| "ok".to_string()).unwrap_or_else(|f| f.code.clone());
        eprintln!("{}", debug_line(&voice, chars, done.as_ref().ok().map(|d| &d.got), &result));
    }
    match done {
        Err(f) => end(&f, how),
        Ok(Done { got, file: Some((path, rate, bytes)) }) => {
            if json_out {
                println!("{}", json!({"ok": true, "file": path, "sample_rate": rate, "ms_first": got.ms_first, "ms_total": got.ms_total, "bytes": bytes}));
            } else {
                println!("{}", path.display());
            }
            let _ = std::io::stdout().flush();
            std::process::exit(0)
        }
        Ok(_) => std::process::exit(0),
    }
}

pub async fn run(what: What) -> ! {
    match what {
        What::Check { json } => std::process::exit(crate::speak_check::run(json).await),
        What::Say { who, text, out, json } => say(who, text, out, json).await,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::net::TcpListener;

    fn p(args: &[&str]) -> Result<What, String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn words(who: &str, t: &str) -> What {
        What::Say { who: who.into(), text: Text::Words(t.into()), out: None, json: false }
    }

    #[test]
    fn parses_the_three_forms() {
        assert_eq!(p(&["小三", "--", "你好", "世界"]), Ok(words("小三", "你好 世界")));
        assert_eq!(p(&["小三", "你好"]), Ok(words("小三", "你好")));
        assert_eq!(p(&["小三", "--", "--json", "-"]), Ok(words("小三", "--json -")));
        assert_eq!(
            p(&["785642303", "--out", "a.wav", "--json", "-"]),
            Ok(What::Say { who: "785642303".into(), text: Text::Stdin, out: Some("a.wav".into()), json: true })
        );
        // --json without --out: the sound still on stdout, a failure as JSON on stderr (R3.10 note).
        assert_eq!(p(&["小三", "--json", "--", "你好"]), Ok(What::Say { who: "小三".into(), text: Text::Words("你好".into()), out: None, json: true }));
        assert_eq!(p(&["check"]), Ok(What::Check { json: false }));
        assert_eq!(p(&["check", "--json"]), Ok(What::Check { json: true }));
        let long = "字".repeat(MAX_CHARS);
        assert!(p(&["小三", "--", &long]).is_ok());
    }

    #[test]
    fn bad_usage() {
        let long = "字".repeat(MAX_CHARS + 1);
        for (args, why) in [
            (&[][..], NO_WHO.to_string()),
            (&["-"][..], NO_WHO.into()),
            (&["小三"][..], NO_TEXT.into()),
            (&["小三", "--"][..], NO_TEXT.into()),
            (&["小三", "--", "  "][..], "要说的话是空的".into()),
            (&["小三", "--", &long][..], "一次最多 2000 个字（这次 2001 个）".into()),
            (&["小三", "-", "你好"][..], "写了 - 就从标准输入读，不要再写话".into()),
            (&["小三", "--speed", "2", "--", "你好"][..], "不认识的选项：--speed".into()),
            (&["小三", "--url", "http://x", "--", "你好"][..], "不认识的选项：--url".into()),
            (&["小三", "--out"][..], "--out 后面要写文件".into()),
            (&["小三", "--out", "--json"][..], "--out 后面要写文件".into()),
            (&["check", "--out", "x"][..], "不认识的选项：--out".into()),
            (&["check", "now"][..], "多写了：now".into()),
        ] {
            assert_eq!(p(args), Err(why), "{args:?}");
        }
    }

    fn ok(host: &str, port: u16, prefix: &str) -> Loaded {
        Loaded::Ok(Gateway { host: host.into(), port, prefix: prefix.into(), key: "k".into() })
    }

    #[test]
    fn urls_as_the_app_reads_them() {
        assert_eq!(gateway_of("localhost:28001/", " k "), ok("localhost", 28001, ""));
        assert_eq!(gateway_of(" http://localhost:28001 ", "k"), ok("localhost", 28001, ""));
        assert_eq!(gateway_of("HTTP://10.0.0.2", "k"), ok("10.0.0.2", 80, ""));
        assert_eq!(gateway_of("http://[::1]:9/gw/", "k"), ok("::1", 9, "/gw"));
        assert_eq!(gateway_of("https://x", "k"), Loaded::Https);
        for (url, key) in [("", "k"), ("http://x", ""), ("http://x", "  "), ("ftp://x", "k"), ("http://u@x", "k"), ("http://x:0", "k"), ("http://x:99999", "k"), ("http://:80", "k"), ("http://x/?a", "k"), ("http://x", "a\r\nb")] {
            assert_eq!(gateway_of(url, key), Loaded::Bad, "{url} {key:?}");
        }
        let Loaded::Ok(g) = gateway_of("http://[::1]:9", "secret-key") else { panic!() };
        assert_eq!(g.addr(), "[::1]:9");
        assert!(!format!("{g:?}").contains("secret-key"));
    }

    #[test]
    fn llm_json_states() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), Loaded::Missing);
        let f = d.path().join(LLM_FILE);
        for bad in ["", "garbage", "[]", "{}", r#"{"url": "http://x"}"#, r#"{"url": 1, "key": "k"}"#] {
            std::fs::write(&f, bad).unwrap();
            assert_eq!(load(d.path()), Loaded::Bad, "{bad}");
        }
        std::fs::write(&f, r#"{"url": "http://localhost:28001", "key": "k"}"#).unwrap();
        assert_eq!(load(d.path()), ok("localhost", 28001, ""));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
            // root reads it anyway
            if std::fs::read(&f).is_err() {
                assert_eq!(load(d.path()), Loaded::Unreadable);
            }
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(gateway(Loaded::Missing).unwrap_err().code, "no_gateway");
        assert_eq!(gateway(Loaded::Bad).unwrap_err().code, "no_gateway");
        assert_eq!(gateway(Loaded::Unreadable).unwrap_err(), said("sandbox", None));
        assert_eq!(said("sandbox", None).message, "这个终端读不了网关的设置（可能在沙箱里）。");
        assert_eq!(said("no_gateway", None).message, "还没填大模型网关的接入点。在 rApp 的设置里填上地址和 key。");
    }

    pub(crate) fn gw(port: u16) -> Gateway {
        Gateway { host: "127.0.0.1".into(), port, prefix: String::new(), key: "sk-test-0123456789".into() }
    }

    #[test]
    fn request_is_exact() {
        let mut g = gw(28001);
        g.prefix = "/gw".into();
        let body = speech_body("你好", "785642303");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({"model": "tts-lite", "input": "你好", "voice": "785642303", "response_format": "wav", "stream": true})
        );
        let r = String::from_utf8(request(&g, "POST", SPEECH, Some(&body))).unwrap();
        let (head, b) = r.split_once("\r\n\r\n").unwrap();
        let lines: Vec<&str> = head.split("\r\n").collect();
        assert_eq!(lines[0], "POST /gw/v1/audio/speech HTTP/1.1");
        assert!(lines.contains(&"Host: 127.0.0.1:28001"));
        assert!(lines.contains(&"Authorization: Bearer sk-test-0123456789"));
        assert!(lines.contains(&format!("Content-Length: {}", body.len()).as_str()));
        assert_eq!(b, body);
        let r = String::from_utf8(request(&gw(1), "GET", MODELS, None)).unwrap();
        assert!(r.starts_with("GET /v1/models HTTP/1.1\r\n") && r.ends_with("\r\n\r\n"));
    }

    #[test]
    fn chunked_in_any_cut() {
        let wire = b"4;x=y\r\nRIFF\r\n3\r\nabc\r\n10\r\n0123456789abcdef\r\n0\r\nTrailer: 1\r\n\r\nJUNK";
        let want = b"RIFFabc0123456789abcdef".to_vec();
        for cut in 0..wire.len() {
            let (mut c, mut out) = (Chunked::default(), Vec::new());
            c.feed(&wire[..cut], &mut out).unwrap();
            c.feed(&wire[cut..], &mut out).unwrap();
            assert_eq!(out, want, "cut at {cut}");
            assert!(c.done());
        }
        // Byte by byte, data comes out before its chunk is whole.
        let (mut c, mut out) = (Chunked::default(), Vec::new());
        c.feed(b"10\r\n01", &mut out).unwrap();
        assert_eq!(out, b"01");
        assert!(!c.done());
        assert!(Chunked::default().feed(b"zz\r\n", &mut Vec::new()).is_err());
        assert!(Chunked::default().feed(b"1\r\naXX\r\n", &mut Vec::new()).is_err());
    }

    #[test]
    fn refusals_say_the_right_thing() {
        let k = "sk-test-0123456789";
        let gw_err = |code: &str, m: &str| json!({"error": {"message": m, "type": "x", "code": code}}).to_string().into_bytes();
        assert_eq!(refusal(401, &gw_err("invalid_api_key", "key 不对"), k), said("gateway_auth", None));
        assert_eq!(said("gateway_auth", None).message, "大模型网关不认这把 key。");
        assert_eq!(refusal(401, b"", k).code, "gateway_auth");
        assert_eq!(refusal(404, &gw_err("model_not_found", "模型 \"tts-lite\" 没有配置"), k), said("no_tts", None));
        assert_eq!(said("no_tts", None).message, "大模型网关里没有配 tts-lite。");
        let tts = |code: &str, m: &str| json!({"error": {"code": code, "message": m}}).to_string().into_bytes();
        assert_eq!(refusal(404, &tts("E-NO-VOICE", "785642303 还没有声纹"), k), fail("E-NO-VOICE", "785642303 还没有声纹"));
        assert_eq!(refusal(503, &tts("E-BUSY", "排队满了，过两秒再来"), k), fail("E-BUSY", "排队满了，过两秒再来"));
        assert_eq!(refusal(504, &tts("E-TIMEOUT", ""), k), fail("E-TIMEOUT", "合成服务没有说成（E-TIMEOUT）。"));
        assert_eq!(refusal(502, &gw_err("upstream_unreachable", "连不上 127.0.0.1:8102"), k), fail("upstream_unreachable", "大模型网关说：连不上 127.0.0.1:8102"));
        assert_eq!(refusal(500, b"oops", k), fail("gateway_error", "大模型网关回了 HTTP 500。"));
    }

    #[test]
    fn key_never_in_a_message() {
        let k = "sk-test-0123456789";
        let body = json!({"error": {"code": "E-AUTH", "message": format!("口令不对：Bearer {k}\n第二行")}}).to_string();
        let f = refusal(401, body.as_bytes(), k);
        assert!(!f.message.contains(k) && !f.message.contains('\n'), "{f:?}");
        let body = json!({"error": {"code": k, "message": k}}).to_string();
        let f = refusal(400, body.as_bytes(), k);
        assert!(!f.code.contains(k) && !f.message.contains(k), "{f:?}");
    }

    #[derive(Clone)]
    pub(crate) enum Step {
        Send(Vec<u8>),
        Wait(u64),
        Hang,
    }

    pub(crate) fn chunk(b: &[u8]) -> Vec<u8> {
        let mut c = format!("{:x}\r\n", b.len()).into_bytes();
        c.extend_from_slice(b);
        c.extend_from_slice(b"\r\n");
        c
    }

    pub(crate) const OK_HEAD: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ntransfer-encoding: chunked\r\n\r\n";

    async fn read_request(s: &mut TcpStream) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut b = [0u8; 4096];
        loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..i]).to_lowercase();
                let n: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).map(|v| v.trim().parse().unwrap()).unwrap_or(0);
                if buf.len() >= i + 4 + n {
                    return buf;
                }
            }
            match s.read(&mut b).await {
                Ok(0) | Err(_) => return buf,
                Ok(n) => buf.extend_from_slice(&b[..n]),
            }
        }
    }

    /// A gateway that takes one request and answers with `steps`; the handle gives the request.
    pub(crate) async fn fake(steps: Vec<Step>) -> (Gateway, tokio::task::JoinHandle<Vec<u8>>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let h = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let req = read_request(&mut s).await;
            for st in steps {
                match st {
                    Step::Send(b) => {
                        if s.write_all(&b).await.is_err() {
                            break;
                        }
                    }
                    Step::Wait(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
                    Step::Hang => tokio::time::sleep(Duration::from_secs(3600)).await,
                }
            }
            req
        });
        (gw(port), h)
    }

    fn audio(n: usize) -> Vec<u8> {
        let mut a = crate::speak_wav::streamed_header(24000);
        a.extend((0..n).map(|i| i as u8));
        a
    }

    const QUICK: Limits = Limits { first: Duration::from_millis(400), stall: Duration::from_millis(400), total: Duration::from_secs(5) };

    #[tokio::test]
    async fn fetch_streams_and_counts() {
        let a = audio(100);
        let (g, h) = fake(vec![Step::Send(OK_HEAD.to_vec()), Step::Send(chunk(&a[..44])), Step::Wait(50), Step::Send(chunk(&a[44..])), Step::Send(b"0\r\n\r\n".to_vec())]).await;
        let mut keep = Keep::default();
        let got = fetch(&g, &speech_body("你好", "785642303"), QUICK, &mut keep).await.unwrap();
        assert_eq!(keep.0, a);
        assert_eq!(got.bytes, 144);
        assert!(got.ms_first >= 50 && got.ms_total >= got.ms_first, "{got:?}");
        let req = String::from_utf8(h.await.unwrap()).unwrap();
        assert!(req.starts_with("POST /v1/audio/speech HTTP/1.1\r\n"));
        let body: Value = serde_json::from_str(req.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["voice"], "785642303");
    }

    #[tokio::test]
    async fn plain_length_and_close_bodies() {
        let a = audio(10);
        let mut head = format!("HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: {}\r\n\r\n", a.len()).into_bytes();
        head.extend_from_slice(&a);
        let (g, _h) = fake(vec![Step::Send(head), Step::Hang]).await;
        let mut keep = Keep::default();
        fetch(&g, "{}", QUICK, &mut keep).await.unwrap();
        assert_eq!(keep.0, a);
        // Neither length nor chunks (speak-empty): a cut would look like the end, so it is not taken, and nothing goes on.
        let mut head = b"HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\n\r\n".to_vec();
        head.extend_from_slice(&a);
        let (g, _h) = fake(vec![Step::Send(head)]).await;
        let mut keep = Keep::default();
        let f = fetch(&g, "{}", QUICK, &mut keep).await.unwrap_err();
        assert_eq!(f, fail("gateway_error", "大模型网关回的声音没写长度也没分块，听不出说完了没有。"));
        assert!(keep.0.is_empty());
    }

    #[tokio::test]
    async fn json_200_is_not_audio() {
        let (g, _h) = fake(vec![Step::Send(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\n\r\n{}".to_vec())]).await;
        assert_eq!(fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err(), said("bad_audio", None));
        let (g, _h) = fake(vec![Step::Send(OK_HEAD.to_vec()), Step::Send(b"0\r\n\r\n".to_vec())]).await;
        assert_eq!(fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err().code, "bad_audio");
    }

    #[tokio::test]
    async fn cut_off_is_a_failure() {
        let a = audio(100);
        let mut piece = format!("{:x}\r\n", a.len()).into_bytes();
        piece.extend_from_slice(&a[..60]);
        let (g, _h) = fake(vec![Step::Send(OK_HEAD.to_vec()), Step::Send(piece)]).await;
        let f = fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err();
        assert_eq!(f, fail("gateway_error", "大模型网关的回答断在半中间：收到不到 0.1 秒的声音后，连接被关掉了。"));
    }

    /// speak-empty: where it broke and how, in the words; a hang-up on purpose (check) asks nothing more.
    #[test]
    fn wav_says_where_it_broke() {
        let h = crate::speak_wav::streamed_header(24000);
        let mut w = Wav::default();
        assert_eq!(w.take(&h[..30]).unwrap(), Vec::<u8>::new(), "a header not yet whole is held");
        assert_eq!(w.cut(Cut::Reset).message, "大模型网关的回答断在 WAV 文件头里：收到 30 字节后，连接被重置了。");
        assert_eq!(w.whole().unwrap_err().message, "大模型网关回的声音不完整：WAV 文件头只有 30 字节。");
        let mut rest = h[30..].to_vec();
        rest.extend_from_slice(&[0u8; 48000 * 3 / 2]);
        assert_eq!(w.take(&rest).unwrap().len(), 44 + 72000, "the header goes on with what came after it");
        assert_eq!(w.sound, 72000);
        assert_eq!(w.cut(Cut::Garbled).message, "大模型网关的回答断在半中间：收到 1.5 秒的声音后，回答的分块乱了。");
        assert!(w.whole().is_ok());
        assert_eq!(w.take(&[1]).unwrap(), [1]);
        assert_eq!(w.whole().unwrap_err(), fail("gateway_error", "大模型网关的回答断在半中间：收到 1.5 秒的声音，最后一个采样只有一半。"));
        assert_eq!(Wav::default().take(b"RIFX").unwrap_err(), said("bad_audio", None));
    }

    #[tokio::test]
    async fn refusals_come_from_the_wire() {
        let body = json!({"error": {"code": "E-NO-VOICE", "message": "785642303 还没有声纹"}}).to_string();
        let r = format!("HTTP/1.1 404 Not Found\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len());
        let (g, _h) = fake(vec![Step::Send(r.into_bytes()), Step::Hang]).await;
        assert_eq!(fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err(), fail("E-NO-VOICE", "785642303 还没有声纹"));
    }

    #[tokio::test]
    async fn no_redirect_followed() {
        let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let there = other.local_addr().unwrap().port();
        let r = format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: http://127.0.0.1:{there}/v1/audio/speech\r\ncontent-length: 0\r\n\r\n");
        let (g, _h) = fake(vec![Step::Send(r.into_bytes())]).await;
        assert_eq!(fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err(), fail("gateway_error", "大模型网关回了 HTTP 307。"));
        assert!(timeout(Duration::from_millis(300), other.accept()).await.is_err(), "the other server was asked");
    }

    #[tokio::test]
    async fn first_wait_and_stall() {
        let (g, _h) = fake(vec![Step::Hang]).await;
        let t = std::time::Instant::now();
        assert_eq!(fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err(), fail("timeout", "0 秒没有声音，放弃了。"));
        assert!(t.elapsed() < Duration::from_secs(2));
        let a = audio(10);
        let (g, _h) = fake(vec![Step::Send(OK_HEAD.to_vec()), Step::Send(chunk(&a)), Step::Hang]).await;
        assert_eq!(fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err(), fail("timeout", "0 秒没有新的声音，放弃了。"));
        // Only the header: no sound yet, so it is the first wait that ends it.
        let (g, _h) = fake(vec![Step::Send(OK_HEAD.to_vec()), Step::Send(chunk(&a[..44])), Step::Hang]).await;
        assert_eq!(fetch(&g, "{}", QUICK, &mut Keep::default()).await.unwrap_err().message, "0 秒没有声音，放弃了。");
        assert_eq!(said("timeout", None).message, "20 秒没有声音，放弃了。");
    }

    #[tokio::test]
    async fn refused_connect() {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let f = fetch(&gw(port), "{}", QUICK, &mut Keep::default()).await.unwrap_err();
        assert_eq!(f, fail("gateway_unreachable", format!("连不上大模型网关（127.0.0.1:{port}）。")));
    }

    struct FirstOnly(u64);
    impl Sink for FirstOnly {
        fn put(&mut self, piece: &[u8]) -> Result<bool, Fail> {
            self.0 += piece.len() as u64;
            Ok(self.0 <= WAV_HEAD)
        }
    }

    #[tokio::test]
    async fn a_sink_may_hang_up_early() {
        let a = audio(10);
        let (g, _h) = fake(vec![Step::Send(OK_HEAD.to_vec()), Step::Send(chunk(&a)), Step::Hang]).await;
        let got = fetch(&g, "{}", QUICK, &mut FirstOnly(0)).await.unwrap();
        assert_eq!(got.bytes, 54);
    }

    #[test]
    fn names_become_device_ids() {
        let hosts: Vec<Value> = [
            json!({"device": "785642303", "device_name": "Mini", "local": true, "name": "小三"}),
            json!({"device": "183996212", "device_name": "Xiaobu", "local": false, "name": "小布"}),
            json!({"device": "111", "device_name": "A", "local": false, "name": "同名"}),
            json!({"device": "222", "device_name": "B", "local": false, "name": "同名"}),
        ]
        .iter()
        .map(crate::mcp::host_of)
        .collect();
        assert_eq!(voice_among(&hosts, "小三"), Ok("785642303".into()));
        assert_eq!(voice_among(&hosts, "xiaobu"), Ok("183996212".into()));
        assert_eq!(voice_among(&hosts, "183996212"), Ok("183996212".into()));
        assert_eq!(voice_among(&hosts, "同名").unwrap_err().code, "ambiguous");
        assert_eq!(voice_among(&hosts, "谁").unwrap_err(), fail("no_host", "不认识「谁」：用 rapp chat ls 看有哪几位，写设备号或名字。"));
        assert!(is_device_id("785642303") && !is_device_id("小三") && !is_device_id("") && !is_device_id("12a"));
    }

    #[test]
    fn failures_told_three_ways() {
        let f = fail("E-NO-VOICE", "785642303 还没有声纹");
        let obj = r#"{"error":"E-NO-VOICE","message":"785642303 还没有声纹","ok":false}"#;
        let parsed = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert_eq!(failure_lines(&f, Report::Plain), (None, "785642303 还没有声纹".to_string()));
        let (out, err) = failure_lines(&f, Report::JsonOut);
        assert_eq!((parsed(&out.unwrap()), err.as_str()), (parsed(obj), "785642303 还没有声纹"));
        let (out, err) = failure_lines(&f, Report::JsonErr);
        assert_eq!(out, None, "nothing but WAV on stdout");
        assert!(!err.contains('\n'));
        assert_eq!(parsed(&err), parsed(obj));
        assert_eq!(Report::of(true, false), Report::JsonErr);
        assert_eq!(Report::of(true, true), Report::JsonOut);
        assert_eq!(Report::of(false, true), Report::Plain);
    }

    #[test]
    fn debug_line_has_no_words() {
        let got = Got { ms_first: 412, ms_total: 1830, bytes: 9 };
        assert_eq!(debug_line("785642303", 12, Some(&got), "ok"), "rapp speak: voice=785642303 chars=12 ms_first=412 ms_total=1830 result=ok");
        assert_eq!(debug_line("小三", 3, None, "no_gateway"), "rapp speak: voice=小三 chars=3 ms_first=- ms_total=- result=no_gateway");
    }

    #[test]
    fn whole_file_or_none() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.wav");
        assert_eq!(write_whole(&f, b"abc").unwrap(), f);
        assert_eq!(std::fs::read(&f).unwrap(), b"abc");
        let missing = d.path().join("no/such/dir/a.wav");
        assert!(write_whole(&missing, b"abc").is_err());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
}
