//! `rapp speak` as the round table runs it (rapp-speak spec §7): the program itself, against a fake gateway that streams WAV in
//! chunks and, where a name is to be resolved or a risk card checked, the fake service IPC. `llm.json` lives in a temporary
//! `RAPP_LOCAL`; nothing here reaches rapp-llm or the speech service.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

const KEY: &str = "sk-speak-test-7f3a9c";
const WORDS: &str = "活干完了三处改动都过了测试";

#[derive(Clone)]
enum Step {
    Send(Vec<u8>),
    Wait(u64),
    Until(Arc<Notify>),
    Hang,
    /// A chunk every 100 ms until the other end is gone.
    Forever(Vec<u8>),
    /// The connection reset (RST), not closed: a relay that broke under the gateway.
    Reset,
}

#[derive(Clone, Debug)]
struct Req {
    line: String,
    head: String,
    body: Value,
}

#[derive(Clone)]
struct Fake {
    port: u16,
    reqs: Arc<Mutex<Vec<Req>>>,
    conns: Arc<AtomicUsize>,
    gone: Arc<AtomicBool>,
}

fn chunk(b: &[u8]) -> Vec<u8> {
    let mut c = format!("{:x}\r\n", b.len()).into_bytes();
    c.extend_from_slice(b);
    c.extend_from_slice(b"\r\n");
    c
}

const OK_HEAD: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ntransfer-encoding: chunked\r\n\r\n";
const END: &[u8] = b"0\r\n\r\n";

fn wav_head() -> Vec<u8> {
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF\xff\xff\xff\xffWAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&24000u32.to_le_bytes());
    h.extend_from_slice(&48000u32.to_le_bytes());
    h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&16u16.to_le_bytes());
    h.extend_from_slice(b"data\xff\xff\xff\xff");
    h
}

fn pcm(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed)).collect()
}

fn json_reply(status: &str, body: &Value) -> Vec<u8> {
    let b = body.to_string();
    format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{b}", b.len()).into_bytes()
}

async fn read_req(s: &mut TcpStream) -> Option<Req> {
    let mut buf = Vec::new();
    let mut b = [0u8; 4096];
    loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..i]).to_string();
            let n: usize = head.to_lowercase().lines().find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
            if buf.len() >= i + 4 + n {
                let body = serde_json::from_slice(&buf[i + 4..i + 4 + n]).unwrap_or(Value::Null);
                return Some(Req { line: head.lines().next().unwrap_or_default().to_string(), head, body });
            }
        }
        let n = s.read(&mut b).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&b[..n]);
    }
}

/// A gateway for any number of requests; `answer` says what each gets.
async fn gateway(answer: impl Fn(&Req) -> Vec<Step> + Send + Sync + 'static) -> Fake {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fake = Fake { port: l.local_addr().unwrap().port(), reqs: Default::default(), conns: Default::default(), gone: Default::default() };
    let f = fake.clone();
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            f.conns.fetch_add(1, Ordering::SeqCst);
            let (f, answer) = (f.clone(), answer.clone());
            tokio::spawn(async move {
                let Some(req) = read_req(&mut s).await else { return };
                f.reqs.lock().unwrap().push(req.clone());
                for st in answer(&req) {
                    match st {
                        Step::Send(b) => {
                            if s.write_all(&b).await.is_err() {
                                f.gone.store(true, Ordering::SeqCst);
                                return;
                            }
                        }
                        Step::Wait(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
                        Step::Until(n) => n.notified().await,
                        Step::Hang => {
                            let mut b = [0u8; 16];
                            // Hangs until the other end closes.
                            while matches!(s.read(&mut b).await, Ok(n) if n > 0) {}
                            f.gone.store(true, Ordering::SeqCst);
                            return;
                        }
                        Step::Reset => {
                            #[allow(deprecated)]
                            let _ = s.set_linger(Some(Duration::ZERO));
                            return;
                        }
                        Step::Forever(b) => loop {
                            if s.write_all(&chunk(&b)).await.is_err() || s.flush().await.is_err() {
                                f.gone.store(true, Ordering::SeqCst);
                                return;
                            }
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        },
                    }
                }
            });
        }
    });
    fake
}

/// The usual speech answer: the header with the first piece, then two more 200 ms apart.
fn three_pieces() -> (Vec<Step>, Vec<u8>) {
    let (a, b, c) = (pcm(400, 1), pcm(400, 2), pcm(400, 3));
    let mut first = wav_head();
    first.extend_from_slice(&a);
    let all = [first.clone(), b.clone(), c.clone()].concat();
    (vec![Step::Send(OK_HEAD.to_vec()), Step::Send(chunk(&first)), Step::Wait(200), Step::Send(chunk(&b)), Step::Wait(200), Step::Send(chunk(&c)), Step::Send(END.to_vec())], all)
}

/// A temporary data root with `local/llm.json` pointing at `port`.
fn root(port: Option<u16>) -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let local = d.path().join("local");
    std::fs::create_dir_all(&local).unwrap();
    if let Some(p) = port {
        std::fs::write(local.join("llm.json"), json!({"url": format!("localhost:{p}/"), "key": KEY}).to_string()).unwrap();
    }
    (d, local)
}

/// A fake service on TCP: every connection's one command answered with `answer`; what was asked is kept.
async fn service(local: &Path, answer: fn(&Value) -> Value) -> Arc<Mutex<Vec<Value>>> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::fs::write(local.join("ipc.token"), "tok\n").unwrap();
    std::fs::write(local.join("ports.json"), json!({"ipc_port": l.local_addr().unwrap().port()}).to_string()).unwrap();
    l.set_nonblocking(true).unwrap();
    let l = TcpListener::from_std(l).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = asked.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            let kept = kept.clone();
            tokio::spawn(async move {
                let (r, mut w) = tcp.into_split();
                let mut lines = BufReader::new(r).lines();
                let first: Value = serde_json::from_str(&lines.next_line().await.ok().flatten().unwrap_or_default()).unwrap_or_default();
                if first["token"] != "tok" {
                    return;
                }
                let Some(cmd) = lines.next_line().await.ok().flatten().and_then(|l| serde_json::from_str::<Value>(&l).ok()) else { return };
                kept.lock().unwrap().push(cmd.clone());
                let _ = w.write_all(format!("{}\n", answer(&cmd)).as_bytes()).await;
                let _ = lines.next_line().await;
            });
        }
    });
    asked
}

fn usual(cmd: &Value) -> Value {
    match cmd["cmd"].as_str() {
        Some("risk_check") => json!({"ok": true}),
        Some("chat_ls") => json!({"ok": true, "hosts": [
            {"device": "785642303", "device_name": "Mini", "local": true, "name": "小三", "status": "idle"},
            {"device": "183996212", "device_name": "Xiaobu", "local": false, "name": "小布", "status": "working"}]}),
        _ => json!({"ok": false, "error": "unknown cmd"}),
    }
}

fn rapp(local: &Path, args: &[&str]) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"));
    c.arg("speak")
        .args(args)
        .env("RAPP_LOCAL", local)
        .env_remove("RAPP_TERM")
        .env_remove("RAPP_SPEAK_DEBUG")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    c
}

struct Ran {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: String,
}

async fn run(mut c: tokio::process::Command) -> Ran {
    let o = tokio::time::timeout(Duration::from_secs(60), c.output()).await.expect("it ends").unwrap();
    Ran { code: o.status.code(), stdout: o.stdout, stderr: String::from_utf8_lossy(&o.stderr).into_owned() }
}

/// T3: the first piece is on stdout before the gateway sends the second.
#[tokio::test]
async fn streams_before_the_second_piece() {
    let go = Arc::new(Notify::new());
    let (mut steps, all) = three_pieces();
    steps.insert(2, Step::Until(go.clone()));
    let fake = gateway(move |_| steps.clone()).await;
    let (_d, local) = root(Some(fake.port));
    let mut child = rapp(&local, &["785642303", "--", "你好"]).spawn().unwrap();
    let mut out = child.stdout.take().unwrap();
    let mut got = vec![0u8; 444];
    tokio::time::timeout(Duration::from_secs(10), out.read_exact(&mut got)).await.expect("the first piece came out on its own").unwrap();
    assert_eq!(got, all[..444]);
    go.notify_one();
    let mut rest = Vec::new();
    out.read_to_end(&mut rest).await.unwrap();
    got.extend_from_slice(&rest);
    assert_eq!(got, all, "stdout is the gateway's bytes as they are, nothing else");
    assert_eq!(child.wait().await.unwrap().code(), Some(0));
    // T2: the request.
    let reqs = fake.reqs.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].line, "POST /v1/audio/speech HTTP/1.1");
    assert!(reqs[0].head.contains(&format!("Authorization: Bearer {KEY}")));
    assert_eq!(reqs[0].body, json!({"model": "tts-lite", "input": "你好", "voice": "785642303", "response_format": "wav", "stream": true}));
}

/// T2, R3.1: a name goes as its device id.
#[tokio::test]
async fn name_becomes_device_id() {
    let fake = gateway(|_| three_pieces().0).await;
    let (_d, local) = root(Some(fake.port));
    let asked = service(&local, usual).await;
    let r = run(rapp(&local, &["小布", "--", "你", "好"])).await;
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert_eq!(fake.reqs.lock().unwrap()[0].body["voice"], "183996212");
    assert_eq!(fake.reqs.lock().unwrap()[0].body["input"], "你 好");
    let cmds: Vec<Value> = asked.lock().unwrap().iter().map(|c| c["cmd"].clone()).collect();
    assert_eq!(cmds, [json!("risk_check"), json!("chat_ls")], "nothing else is asked of the service, and the words never go to it");
}

/// T4: --out writes a WAV whose lengths are right; --json says so.
#[tokio::test]
async fn out_writes_a_whole_wav() {
    let fake = gateway(|_| three_pieces().0).await;
    let (d, local) = root(Some(fake.port));
    let file = d.path().join("a.wav");
    let r = run(rapp(&local, &["785642303", "--out", file.to_str().unwrap(), "--json", "--", "你好"])).await;
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    let v: Value = serde_json::from_slice(&r.stdout).unwrap();
    let wav = std::fs::read(&file).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["file"], file.to_str().unwrap());
    assert_eq!(v["sample_rate"], 24000);
    assert_eq!(v["bytes"], wav.len());
    assert!(v["ms_first"].as_u64().unwrap() <= v["ms_total"].as_u64().unwrap());
    assert!(v["ms_total"].as_u64().unwrap() >= 400);
    assert_eq!(wav.len(), 44 + 1200);
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 1200);
    assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 1200);
    // Without --json: the path alone.
    let r = run(rapp(&local, &["785642303", "--out", file.to_str().unwrap(), "--", "你好"])).await;
    assert_eq!(String::from_utf8(r.stdout).unwrap().trim(), file.to_str().unwrap());
}

/// T4: broken off midway, no file and no half file.
#[tokio::test]
async fn out_failure_leaves_no_file() {
    let fake = gateway(|_| {
        let mut first = wav_head();
        first.extend_from_slice(&pcm(400, 1));
        let mut half = format!("{:x}\r\n", 800).into_bytes();
        half.extend_from_slice(&pcm(300, 2));
        vec![Step::Send(OK_HEAD.to_vec()), Step::Send(chunk(&first)), Step::Send(half)]
    })
    .await;
    let (d, local) = root(Some(fake.port));
    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let r = run(rapp(&local, &["785642303", "--out", out.join("a.wav").to_str().unwrap(), "--", "你好"])).await;
    assert_eq!(r.code, Some(1));
    assert_eq!(r.stderr.trim(), "大模型网关的回答断在半中间：收到不到 0.1 秒的声音后，连接被关掉了。");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
}

/// T5: a gateway that never answers: over in 20 s, code 1, timeout.
#[tokio::test]
async fn silent_gateway_ends_in_20_s() {
    let fake = gateway(|_| vec![Step::Hang]).await;
    let (_d, local) = root(Some(fake.port));
    let t = Instant::now();
    let r = run(rapp(&local, &["785642303", "--json", "--", "你好"])).await;
    let took = t.elapsed();
    assert!(took >= Duration::from_secs(19) && took < Duration::from_secs(25), "{took:?}");
    assert_eq!(r.code, Some(1));
    assert!(r.stdout.is_empty());
    let v: Value = serde_json::from_str(r.stderr.trim()).unwrap();
    assert_eq!(v, json!({"ok": false, "error": "timeout", "message": "20 秒没有声音，放弃了。"}));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(fake.gone.load(Ordering::SeqCst), "the gateway saw the connection close");
}

/// T5, R3.8: stdout closed: out within a second, and the gateway sees the connection go.
#[tokio::test]
async fn closed_stdout_ends_it() {
    let fake = gateway(|_| {
        let mut first = wav_head();
        first.extend_from_slice(&pcm(400, 1));
        vec![Step::Send(OK_HEAD.to_vec()), Step::Send(chunk(&first)), Step::Forever(pcm(400, 2))]
    })
    .await;
    let (_d, local) = root(Some(fake.port));
    let mut child = rapp(&local, &["785642303", "--", "你好"]).spawn().unwrap();
    let mut out = child.stdout.take().unwrap();
    let mut b = [0u8; 100];
    tokio::time::timeout(Duration::from_secs(10), out.read_exact(&mut b)).await.unwrap().unwrap();
    drop(out);
    let t = Instant::now();
    let st = tokio::time::timeout(Duration::from_secs(5), child.wait()).await.expect("it ended").unwrap();
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    assert_eq!(st.code(), Some(1));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(fake.gone.load(Ordering::SeqCst), "the gateway saw the connection close");
}

/// T6 and the R3.10 note: each refusal its code and words; with --json while streaming, one JSON line on stderr and nothing on stdout.
#[tokio::test]
async fn refusals_end_with_1() {
    for (reply, code, message) in [
        (json_reply("401 Unauthorized", &json!({"error": {"message": "key 不对", "type": "authentication_error", "code": "invalid_api_key"}})), "gateway_auth", "大模型网关不认这把 key。"),
        (json_reply("404 Not Found", &json!({"error": {"message": "模型 \"tts-lite\" 没有配置", "type": "invalid_request_error", "code": "model_not_found"}})), "no_tts", "大模型网关里没有配 tts-lite。"),
        (json_reply("404 Not Found", &json!({"error": {"code": "E-NO-VOICE", "message": "785642303 还没有声纹"}})), "E-NO-VOICE", "785642303 还没有声纹"),
        (json_reply("503 Service Unavailable", &json!({"error": {"code": "E-BUSY", "message": "排队满了，过两秒再来"}})), "E-BUSY", "排队满了，过两秒再来"),
    ] {
        let fake = gateway(move |_| vec![Step::Send(reply.clone())]).await;
        let (d, local) = root(Some(fake.port));
        let r = run(rapp(&local, &["785642303", "--", "你好"])).await;
        assert_eq!((r.code, r.stderr.trim()), (Some(1), message), "{code}");
        assert!(r.stdout.is_empty());
        let r = run(rapp(&local, &["785642303", "--json", "--", "你好"])).await;
        assert_eq!(r.code, Some(1));
        assert!(r.stdout.is_empty(), "stdout has nothing but sound");
        assert_eq!(r.stderr.lines().count(), 1, "{}", r.stderr);
        assert_eq!(serde_json::from_str::<Value>(&r.stderr).unwrap(), json!({"ok": false, "error": code, "message": message}));
        let f = d.path().join("a.wav");
        let r = run(rapp(&local, &["785642303", "--out", f.to_str().unwrap(), "--json", "--", "你好"])).await;
        assert_eq!(serde_json::from_slice::<Value>(&r.stdout).unwrap(), json!({"ok": false, "error": code, "message": message}));
        assert_eq!(r.stderr.trim(), message);
        assert!(!f.exists());
    }
}

/// speak-empty (12-31): what the program says for each way the sound can come in less than whole. `stdout` is the bytes it
/// may have let out before it knew; `code` and `message` the one JSON line on stderr with --json.
struct Short {
    name: &'static str,
    steps: Vec<Step>,
    stdout: usize,
    code: &'static str,
    message: &'static str,
}

fn head_then(rest: &[u8]) -> Vec<u8> {
    let mut b = wav_head();
    b.extend_from_slice(rest);
    b
}

fn shorts() -> Vec<Short> {
    let ok = || Step::Send(OK_HEAD.to_vec());
    let sound = head_then(&pcm(4800, 1)); // 0.1 s at 24 kHz, 16-bit mono
    vec![
        Short { name: "200 and no body", steps: vec![ok(), Step::Send(END.to_vec())], stdout: 0, code: "bad_audio", message: "大模型网关回了空的声音。" },
        Short {
            name: "half a WAV header, ended as if whole",
            steps: vec![ok(), Step::Send(chunk(&wav_head()[..20])), Step::Send(END.to_vec())],
            stdout: 0,
            code: "bad_audio",
            message: "大模型网关回的声音不完整：WAV 文件头只有 20 字节。",
        },
        Short {
            name: "the header alone",
            steps: vec![ok(), Step::Send(chunk(&wav_head())), Step::Send(END.to_vec())],
            stdout: 44,
            code: "bad_audio",
            message: "大模型网关回了空的声音：只有 WAV 文件头。",
        },
        Short {
            name: "closed inside the header",
            steps: vec![ok(), Step::Send(chunk(&wav_head()[..20]))],
            stdout: 0,
            code: "gateway_error",
            message: "大模型网关的回答断在 WAV 文件头里：收到 20 字节后，连接被关掉了。",
        },
        Short {
            name: "closed between two chunks",
            steps: vec![ok(), Step::Send(chunk(&sound))],
            stdout: sound.len(),
            code: "gateway_error",
            message: "大模型网关的回答断在半中间：收到 0.1 秒的声音后，连接被关掉了。",
        },
        Short {
            name: "closed inside a chunk",
            steps: vec![ok(), Step::Send(chunk(&sound)), Step::Send([b"1000\r\n".as_slice(), &pcm(100, 2)].concat())],
            stdout: sound.len() + 100,
            code: "gateway_error",
            message: "大模型网关的回答断在半中间：收到 0.1 秒的声音后，连接被关掉了。",
        },
        Short {
            name: "reset",
            steps: vec![ok(), Step::Send(chunk(&sound)), Step::Wait(300), Step::Reset],
            stdout: sound.len(),
            code: "gateway_error",
            message: "大模型网关的回答断在半中间：收到 0.1 秒的声音后，连接被重置了。",
        },
        Short {
            name: "less than its Content-Length",
            steps: vec![Step::Send(b"HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: 100000\r\n\r\n".to_vec()), Step::Send(sound.clone())],
            stdout: sound.len(),
            code: "gateway_error",
            message: "大模型网关的回答断在半中间：收到 0.1 秒的声音后，连接被关掉了。",
        },
        Short {
            name: "no length and not chunked: a cut cannot be told from the end",
            steps: vec![Step::Send(b"HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\nconnection: close\r\n\r\n".to_vec()), Step::Send(sound.clone())],
            stdout: 0,
            code: "gateway_error",
            message: "大模型网关回的声音没写长度也没分块，听不出说完了没有。",
        },
        Short {
            name: "half a sample at the end",
            steps: vec![ok(), Step::Send(chunk(&head_then(&pcm(4801, 1)))), Step::Send(END.to_vec())],
            stdout: 44 + 4801,
            code: "gateway_error",
            message: "大模型网关的回答断在半中间：收到 0.1 秒的声音，最后一个采样只有一半。",
        },
        Short {
            name: "not a WAV",
            steps: vec![ok(), Step::Send(chunk(&[b'A'; 200])), Step::Send(END.to_vec())],
            stdout: 0,
            code: "bad_audio",
            message: "大模型网关回的不是 WAV 声音。",
        },
    ]
}

/// speak-empty: no whole sound, never 0 (spec R3.9, §10.8). Each way it can come short: exit 1, its code, words that say where it
/// broke, and on stdout never more than what came; with --out no file.
#[tokio::test]
async fn short_sound_is_never_0() {
    for s in shorts() {
        let steps = s.steps.clone();
        let fake = gateway(move |_| steps.clone()).await;
        let (d, local) = root(Some(fake.port));
        let r = run(rapp(&local, &["785642303", "--json", "--", "你好"])).await;
        assert_eq!(r.code, Some(1), "{}: {}", s.name, r.stderr);
        assert_eq!(r.stdout.len(), s.stdout, "{}: what went to stdout", s.name);
        assert_eq!(r.stderr.lines().count(), 1, "{}: {}", s.name, r.stderr);
        let v: Value = serde_json::from_str(r.stderr.trim()).unwrap_or_else(|_| panic!("{}: {}", s.name, r.stderr));
        assert_eq!(v, json!({"ok": false, "error": s.code, "message": s.message}), "{}", s.name);
        let f = d.path().join("a.wav");
        let r = run(rapp(&local, &["785642303", "--out", f.to_str().unwrap(), "--", "你好"])).await;
        assert_eq!((r.code, r.stderr.trim()), (Some(1), s.message), "{} with --out", s.name);
        assert!(r.stdout.is_empty() && !f.exists(), "{} with --out", s.name);
    }
}

/// speak-empty: a whole answer by Content-Length is whole, and the header split over many pieces still streams.
#[tokio::test]
async fn whole_by_length_and_header_in_pieces() {
    let sound = head_then(&pcm(4800, 1));
    let s = sound.clone();
    let fake = gateway(move |_| {
        let mut v = vec![Step::Send(format!("HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: {}\r\n\r\n", s.len()).into_bytes())];
        for b in s[..44].chunks(5) {
            v.push(Step::Send(b.to_vec()));
            v.push(Step::Wait(20));
        }
        v.push(Step::Send(s[44..].to_vec()));
        v
    })
    .await;
    let (_d, local) = root(Some(fake.port));
    let r = run(rapp(&local, &["785642303", "--", "你好"])).await;
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert_eq!(r.stdout, sound);
}

/// T7: no llm.json, a broken one, one this program may not read.
#[tokio::test]
async fn no_llm_json() {
    let (_d, local) = root(None);
    let r = run(rapp(&local, &["785642303", "--json", "--", "你好"])).await;
    assert_eq!(r.code, Some(1));
    assert_eq!(serde_json::from_str::<Value>(r.stderr.trim()).unwrap()["error"], "no_gateway");
    std::fs::write(local.join("llm.json"), "{broken").unwrap();
    let r = run(rapp(&local, &["785642303", "--", "你好"])).await;
    assert_eq!((r.code, r.stderr.trim()), (Some(1), "还没填大模型网关的接入点。在 rApp 的设置里填上地址和 key。"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let f = local.join("llm.json");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&f).is_err() {
            let r = run(rapp(&local, &["785642303", "--", "你好"])).await;
            assert_eq!((r.code, r.stderr.trim()), (Some(1), "这个终端读不了网关的设置（可能在沙箱里）。"));
        }
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// T9: in a card marked 外部风险, exit 6 and not one connection to the gateway.
#[tokio::test]
async fn risk_card_sends_nothing() {
    let fake = gateway(|_| three_pieces().0).await;
    let (_d, local) = root(Some(fake.port));
    service(&local, |_| json!({"ok": false, "error": "risk card"})).await;
    for args in [&["785642303", "--", "你好"][..], &["小布", "--", "你好"], &["check"]] {
        let r = run(rapp(&local, args)).await;
        assert_eq!(r.code, Some(6), "{args:?} {}", r.stderr);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fake.conns.load(Ordering::SeqCst), 0);
}

/// T8, A1, A2, A4: after runs that went well and badly, the words and the key are in no file, no output; the gateway named
/// by environment variables gets nothing.
#[tokio::test]
async fn nothing_leaks() {
    let fake = gateway(|req: &Req| {
        if req.body["voice"] == "1" {
            vec![Step::Send(json_reply("503 Service Unavailable", &json!({"error": {"code": "E-BUSY", "message": format!("排队满了 {KEY}")}})))]
        } else {
            three_pieces().0
        }
    })
    .await;
    let decoy = gateway(|_| three_pieces().0).await;
    let (d, local) = root(Some(fake.port));
    let decoy_url = format!("http://127.0.0.1:{}", decoy.port);
    let mut outputs = Vec::new();
    for (voice, out) in [("785642303", None), ("1", None), ("785642303", Some(d.path().join("a.wav")))] {
        let mut c = rapp(&local, &[]);
        c.arg(voice);
        if let Some(o) = &out {
            c.args(["--out", o.to_str().unwrap(), "--json"]);
        }
        c.args(["--", WORDS]);
        for (k, v) in [("RAPP_LLM_URL", &decoy_url), ("OPENAI_BASE_URL", &decoy_url), ("http_proxy", &decoy_url), ("HTTP_PROXY", &decoy_url), ("ALL_PROXY", &decoy_url)] {
            c.env(k, v);
        }
        c.env("HOME", d.path()).env("RAPP_HOME", d.path()).env("RAPP_LOG_DIR", d.path().join("logs")).env("RAPP_SPEAK_DEBUG", "1");
        let r = run(c).await;
        outputs.push(r.stdout.clone());
        outputs.push(r.stderr.clone().into_bytes());
        assert!(r.stderr.contains("rapp speak: voice="), "{}", r.stderr);
    }
    assert_eq!(fake.reqs.lock().unwrap().len(), 3);
    assert_eq!(decoy.conns.load(Ordering::SeqCst), 0, "only the gateway in llm.json is asked");
    let needles = [WORDS.as_bytes(), KEY.as_bytes()];
    for o in &outputs {
        for n in needles {
            assert!(!o.windows(n.len()).any(|w| w == n), "an output has {}", String::from_utf8_lossy(n));
        }
    }
    let mut stack = vec![d.path().to_path_buf()];
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().unwrap() != "llm.json" {
                let b = std::fs::read(&path).unwrap();
                for n in needles {
                    assert!(!b.windows(n.len()).any(|w| w == n), "{} has {}", path.display(), String::from_utf8_lossy(n));
                }
            }
        }
    }
}

/// T1 at the program's end: usage errors exit 2; with --json while streaming, as JSON on stderr.
#[tokio::test]
async fn usage_exits_2() {
    let (_d, local) = root(None);
    let r = run(rapp(&local, &["小三"])).await;
    assert_eq!(r.code, Some(2));
    let r = run(rapp(&local, &["小三", "--json", "--speed", "2", "--", "你好"])).await;
    assert_eq!(r.code, Some(2));
    assert!(r.stdout.is_empty());
    assert_eq!(serde_json::from_str::<Value>(r.stderr.trim()).unwrap(), json!({"ok": false, "error": "usage", "message": "不认识的选项：--speed"}));
    let long = "字".repeat(2001);
    let r = run(rapp(&local, &["小三", "--", &long])).await;
    assert_eq!((r.code, r.stderr.trim()), (Some(2), "一次最多 2000 个字（这次 2001 个）"));
}

/// The words from stdin.
#[tokio::test]
async fn words_from_stdin() {
    let fake = gateway(|_| three_pieces().0).await;
    let (_d, local) = root(Some(fake.port));
    let mut c = rapp(&local, &["785642303", "-"]);
    c.stdin(Stdio::piped());
    let mut child = c.spawn().unwrap();
    let mut i = child.stdin.take().unwrap();
    i.write_all("  第一句。\n第二句\n".as_bytes()).await.unwrap();
    drop(i);
    let o = child.wait_with_output().await.unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(fake.reqs.lock().unwrap()[0].body["input"], "第一句。\n第二句");
}

/// §5 against the fake: four rows good, exit 0.
#[tokio::test]
async fn check_against_the_fake() {
    let fake = gateway(|req: &Req| {
        if req.line.starts_with("GET /v1/models") {
            vec![Step::Send(json_reply("200 OK", &json!({"object": "list", "data": [{"id": "text-lite"}, {"id": "tts-lite"}]})))]
        } else if req.body["voice"] == "785642303" {
            vec![Step::Send(json_reply("404 Not Found", &json!({"error": {"code": "E-NO-VOICE", "message": "还没有声纹"}})))]
        } else {
            let mut s = three_pieces().0;
            s.push(Step::Hang);
            s
        }
    })
    .await;
    let (_d, local) = root(Some(fake.port));
    service(&local, usual).await;
    let r = run(rapp(&local, &["check", "--json"])).await;
    assert_eq!(r.code, Some(0), "{} {}", String::from_utf8_lossy(&r.stdout), r.stderr);
    let v: Value = serde_json::from_slice(&r.stdout).unwrap();
    let levels: Vec<&str> = v["checks"].as_array().unwrap().iter().map(|c| c["level"].as_str().unwrap()).collect();
    assert_eq!(levels, ["ok", "ok", "ok", "ok"], "{v}");
    assert!(v["checks"][3]["why"].as_str().unwrap().contains("小布"), "{v}");
    let voices: Vec<Value> = fake.reqs.lock().unwrap().iter().filter(|r| r.line.starts_with("POST")).map(|r| r.body["voice"].clone()).collect();
    assert_eq!(voices, [json!("785642303"), json!("183996212")], "this device's Host first");
    assert!(!String::from_utf8_lossy(&r.stdout).contains(KEY));
    // No gateway: row 1 ✗, exit 1.
    std::fs::remove_file(local.join("llm.json")).unwrap();
    let r = run(rapp(&local, &["check"])).await;
    assert_eq!(r.code, Some(1));
    assert!(String::from_utf8_lossy(&r.stdout).starts_with("✗ 还没填大模型网关的接入点 → 在 rApp 的设置里填上地址和 key\n"));
}


/// speak-clean: what is in brackets and strings that are no words are not read; the gateway is asked for the rest only.
#[tokio::test]
async fn only_what_is_read_goes_to_the_gateway() {
    let fake = gateway(|_| three_pieces().0).await;
    let (_d, local) = root(Some(fake.port));
    let r = run(rapp(&local, &["785642303", "--", "提交 223bedb16 好了（见 crew/x.md），设备 785642303 在线"])).await;
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert_eq!(fake.reqs.lock().unwrap()[0].body["input"], "提交好了，设备在线");
}

/// speak-clean: with nothing left to read, nothing is said and it is no failure: exit 0, no sound, the gateway not asked.
#[tokio::test]
async fn nothing_left_to_read_says_nothing() {
    let fake = gateway(|_| three_pieces().0).await;
    let (d, local) = root(Some(fake.port));
    let r = run(rapp(&local, &["785642303", "--", "（全在括号里）223bedb16"])).await;
    assert_eq!((r.code, r.stdout.len(), r.stderr.as_str()), (Some(0), 0, ""));
    let out = d.path().join("said.wav");
    let r = run(rapp(&local, &["785642303", "--json", "--out", out.to_str().unwrap(), "--", "`rapp speak` https://rapp.dev"])).await;
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert_eq!(serde_json::from_slice::<Value>(&r.stdout).unwrap(), json!({"ok": true, "file": null, "empty": true}));
    assert!(!out.exists());
    assert_eq!(fake.conns.load(Ordering::SeqCst), 0, "the gateway was never asked");
}
