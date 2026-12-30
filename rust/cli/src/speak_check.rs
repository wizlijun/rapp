//! `rapp speak check [--json]` (rapp-speak spec §5): four rows, as `rapp doctor` and `rapp mcp check` write them, over in
//! 30 seconds (R5.2). What is looked at is gathered first; each row is judged by a function that does no IO. The trial's sound
//! is read up to its first piece and dropped: not played, not kept (R5.1).

use crate::doctor::Level;
use crate::speak::{self, Fail, Gateway, Limits, Loaded, Sink, MODEL, WAV_HEAD};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::time::Instant;

/// R5.2.
const TOTAL: Duration = Duration::from_secs(30);
const MODELS_WAIT: Duration = Duration::from_secs(5);
/// Slower than this to the first sound is a "!" (§5 row 4).
pub const SLOW_MS: u64 = 2000;
const TRIAL_TEXT: &str = "你好";

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: &'static str,
    pub level: Level,
    pub why: String,
    pub fix: Option<String>,
}

fn line(id: &'static str, level: Level, why: impl Into<String>, fix: Option<&str>) -> Line {
    Line { id, level, why: why.into(), fix: fix.map(String::from) }
}

fn bare(m: &str) -> &str {
    m.trim_end_matches('。')
}

/// Row 1: is the endpoint filled in (F1).
pub fn endpoint(l: &Loaded) -> Line {
    match l {
        Loaded::Ok(g) => line("endpoint", Level::Ok, format!("接入点是 http://{}{}", g.addr(), g.prefix), None),
        Loaded::Missing | Loaded::Bad => line("endpoint", Level::Fail, "还没填大模型网关的接入点", Some("在 rApp 的设置里填上地址和 key")),
        Loaded::Https => line("endpoint", Level::Fail, "接入点是 https 的，rapp speak 这一版只连 http://", Some("在 rApp 的设置里填 rapp share 分享来的 http 地址")),
        Loaded::Unreadable => line("endpoint", Level::Fail, "这个终端读不了网关的设置（可能在沙箱里）", Some("在自己的终端里运行 rapp speak check")),
    }
}

/// Row 2: can the gateway be reached, does it take the key. None: not asked.
pub fn gateway(r: Option<&Result<Vec<String>, Fail>>) -> Line {
    match r {
        None => line("gateway", Level::Skip, "没有问网关（接入点没填好）", None),
        Some(Ok(_)) => line("gateway", Level::Ok, "网关连得上，认这把 key", None),
        Some(Err(f)) => line("gateway", Level::Fail, bare(&f.message), Some("看网关那台开着没有；key 对不对")),
    }
}

/// Row 3: has the gateway `tts-lite`.
pub fn tts(r: Option<&Result<Vec<String>, Fail>>) -> Line {
    match r {
        Some(Ok(models)) if models.iter().any(|m| m == MODEL) => line("tts", Level::Ok, format!("网关里有 {MODEL}"), None),
        Some(Ok(_)) => line("tts", Level::Fail, format!("大模型网关里没有配 {MODEL}"), Some("在网关的配置里加上（rapp speak 规格 §6）")),
        _ => line("tts", Level::Skip, format!("没有查有没有 {MODEL}（网关不通）"), None),
    }
}

/// What the trial came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Trial {
    /// A row before it is not good.
    NotRun,
    /// The service could not say who the Hosts are.
    NoHosts(String),
    /// Every Host answered E-NO-VOICE (or there is none).
    NoVoice,
    Said { who: String, ms_first: u64 },
    Failed { who: String, fail: Fail },
}

/// Row 4: a trial "你好" in a Host's voice: how long to the first sound.
pub fn trial(t: &Trial) -> Line {
    match t {
        Trial::NotRun => line("trial", Level::Skip, "没有试说（前面有不通的）", None),
        Trial::NoHosts(why) => line("trial", Level::Skip, format!("没有试说：认不出有哪几位 Host（{}）", bare(why)), Some("打开本机的 rApp 再查")),
        Trial::NoVoice => line("trial", Level::Skip, "还没有哪位造好声纹", Some("等合成服务那边给 Host 造好声纹")),
        Trial::Said { who, ms_first } if *ms_first > SLOW_MS => {
            line("trial", Level::Warn, format!("试说「{TRIAL_TEXT}」：第一块声音用了 {ms_first} 毫秒（{who}的声纹）"), Some("超过 2 秒了：看合成服务那台忙不忙"))
        }
        Trial::Said { who, ms_first } => line("trial", Level::Ok, format!("试说「{TRIAL_TEXT}」：第一块声音 {ms_first} 毫秒（{who}的声纹）"), None),
        Trial::Failed { who, fail } => line("trial", Level::Fail, format!("试说没有成（{who}的声纹）：{}", bare(&fail.message)), Some(format!("看合成服务那台开着没有（{}）", fail.code).as_str())),
    }
}

/// ✗ and ! together.
pub fn steps(lines: &[Line]) -> usize {
    lines.iter().filter(|l| matches!(l.level, Level::Fail | Level::Warn)).count()
}

pub fn render(lines: &[Line]) -> String {
    let mut out: Vec<String> = lines
        .iter()
        .map(|l| {
            let fix = l.fix.as_deref().filter(|_| l.level != Level::Ok).map(|f| format!(" → {f}")).unwrap_or_default();
            format!("{} {}{fix}", l.level.mark(), l.why)
        })
        .collect();
    out.push(String::new());
    out.push(match steps(lines) {
        0 => "都好了。".into(),
        n => format!("还差 {n} 步。"),
    });
    out.join("\n") + "\n"
}

pub fn to_json(lines: &[Line]) -> Value {
    let checks: Vec<Value> = lines
        .iter()
        .map(|l| json!({"id": l.id, "level": l.level.as_str(), "why": l.why, "fix": l.fix.as_ref().filter(|_| l.level != Level::Ok)}))
        .collect();
    json!({"ok": steps(lines) == 0, "steps": steps(lines), "checks": checks})
}

/// 0 nothing ✗ or !, 8 ! only, 1 some ✗ (§5).
pub fn exit_code(lines: &[Line]) -> i32 {
    if lines.iter().any(|l| l.level == Level::Fail) {
        1
    } else if lines.iter().any(|l| l.level == Level::Warn) {
        8
    } else {
        0
    }
}

/// Hangs up once the first sound is in (R5.1).
struct FirstSound(u64);

impl Sink for FirstSound {
    fn put(&mut self, piece: &[u8]) -> Result<bool, Fail> {
        self.0 += piece.len() as u64;
        Ok(self.0 <= WAV_HEAD)
    }
}

fn who_of(h: &Value) -> String {
    let name = crate::say::plain(h["name"].as_str().unwrap_or_default());
    let device = crate::say::plain(h["device"].as_str().unwrap_or_default());
    if name.is_empty() {
        device
    } else {
        name
    }
}

/// This device's Host first, then the others as `chat_ls` lists them: the first that has a voice says "你好" (§10: the gateway
/// has no list of voices, so "the first the gateway gives" is the first Host that is not E-NO-VOICE).
pub async fn try_voices(g: &Gateway, hosts: Result<Vec<Value>, Fail>, deadline: Instant) -> Trial {
    let mut hosts = match hosts {
        Ok(h) => h,
        Err(f) => return Trial::NoHosts(f.message),
    };
    hosts.sort_by_key(|h| h["here"] != true);
    for h in hosts.iter().filter(|h| h["device"].is_string()) {
        let left = deadline.saturating_duration_since(Instant::now());
        let who = who_of(h);
        if left < Duration::from_secs(1) {
            return Trial::Failed { who, fail: speak::said("timeout", None) };
        }
        let limits = Limits { first: left.min(Limits::SPEAK.first), stall: left, total: left };
        let body = speak::speech_body(TRIAL_TEXT, h["device"].as_str().unwrap_or_default());
        match speak::fetch(g, &body, limits, &mut FirstSound(0)).await {
            Ok(got) => return Trial::Said { who, ms_first: got.ms_first },
            Err(f) if f.code == "E-NO-VOICE" => continue,
            Err(fail) => return Trial::Failed { who, fail },
        }
    }
    Trial::NoVoice
}

/// The four rows.
pub async fn gather(local: &Path, deadline: Instant, hosts: impl std::future::Future<Output = Result<Vec<Value>, Fail>>) -> Vec<Line> {
    let loaded = speak::load(local);
    let first = endpoint(&loaded);
    let Loaded::Ok(g) = loaded else { return vec![first, gateway(None), tts(None), trial(&Trial::NotRun)] };
    let m = speak::models(&g, deadline.saturating_duration_since(Instant::now()).min(MODELS_WAIT)).await;
    let has_tts = m.as_ref().is_ok_and(|l| l.iter().any(|x| x == MODEL));
    let t = if has_tts { try_voices(&g, hosts.await, deadline).await } else { Trial::NotRun };
    vec![first, gateway(Some(&m)), tts(Some(&m)), trial(&t)]
}

/// `rapp speak check`: the exit code. A card marked 外部风险 ends with 6 first.
pub async fn run(json_out: bool) -> i32 {
    let deadline = Instant::now() + TOTAL;
    crate::ipc::risk_check().await;
    let lines = gather(&crate::ipc::local_dir(), deadline, speak::hosts()).await;
    if json_out {
        println!("{}", to_json(&lines));
    } else {
        print!("{}", render(&lines));
    }
    exit_code(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speak::tests::{chunk, gw, OK_HEAD};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn f(code: &str, m: &str) -> Fail {
        Fail { code: code.into(), message: m.into() }
    }

    #[test]
    fn row_one() {
        let Loaded::Ok(g) = speak::gateway_of("localhost:28001", "k") else { panic!() };
        assert_eq!(endpoint(&Loaded::Ok(g)), line("endpoint", Level::Ok, "接入点是 http://localhost:28001", None));
        for l in [Loaded::Missing, Loaded::Bad] {
            assert_eq!(endpoint(&l), line("endpoint", Level::Fail, "还没填大模型网关的接入点", Some("在 rApp 的设置里填上地址和 key")));
        }
        assert_eq!(endpoint(&Loaded::Unreadable).level, Level::Fail);
        assert_eq!(endpoint(&Loaded::Https).level, Level::Fail);
    }

    #[test]
    fn rows_two_and_three() {
        let good: Result<Vec<String>, Fail> = Ok(vec!["text-lite".into(), "tts-lite".into()]);
        let no_tts: Result<Vec<String>, Fail> = Ok(vec!["text-lite".into()]);
        let auth: Result<Vec<String>, Fail> = Err(f("gateway_auth", "大模型网关不认这把 key。"));
        assert_eq!(gateway(Some(&good)).level, Level::Ok);
        assert_eq!(gateway(Some(&auth)), line("gateway", Level::Fail, "大模型网关不认这把 key", Some("看网关那台开着没有；key 对不对")));
        assert_eq!(gateway(None).level, Level::Skip);
        assert_eq!(tts(Some(&good)).level, Level::Ok);
        assert_eq!(tts(Some(&no_tts)), line("tts", Level::Fail, "大模型网关里没有配 tts-lite", Some("在网关的配置里加上（rapp speak 规格 §6）")));
        assert_eq!(tts(Some(&auth)).level, Level::Skip);
    }

    #[test]
    fn row_four() {
        assert_eq!(trial(&Trial::Said { who: "小三".into(), ms_first: 412 }), line("trial", Level::Ok, "试说「你好」：第一块声音 412 毫秒（小三的声纹）", None));
        assert_eq!(trial(&Trial::Said { who: "小三".into(), ms_first: 2000 }).level, Level::Ok);
        let slow = trial(&Trial::Said { who: "小三".into(), ms_first: 2001 });
        assert_eq!((slow.level, slow.why.contains("2001 毫秒")), (Level::Warn, true));
        assert_eq!(trial(&Trial::NoVoice), line("trial", Level::Skip, "还没有哪位造好声纹", Some("等合成服务那边给 Host 造好声纹")));
        let bad = trial(&Trial::Failed { who: "小三".into(), fail: f("E-BUSY", "排队满了，过两秒再来") });
        assert_eq!((bad.level, bad.why.as_str()), (Level::Fail, "试说没有成（小三的声纹）：排队满了，过两秒再来"));
        assert_eq!(bad.fix.as_deref(), Some("看合成服务那台开着没有（E-BUSY）"));
        assert_eq!(trial(&Trial::NotRun).level, Level::Skip);
    }

    #[test]
    fn the_ending_and_the_exit() {
        let l = |level| line("x", level, "x", Some("y"));
        assert_eq!(exit_code(&[l(Level::Ok), l(Level::Skip)]), 0);
        assert_eq!(exit_code(&[l(Level::Ok), l(Level::Warn)]), 8);
        assert_eq!(exit_code(&[l(Level::Warn), l(Level::Fail)]), 1);
        assert_eq!(render(&[l(Level::Ok), l(Level::Skip)]), "✓ x\n? x → y\n\n都好了。\n");
        assert_eq!(render(&[l(Level::Fail)]), "✗ x → y\n\n还差 1 步。\n");
        let j = to_json(&[l(Level::Ok), l(Level::Fail)]);
        assert_eq!(j, json!({"ok": false, "steps": 1, "checks": [
            {"id": "x", "level": "ok", "why": "x", "fix": null},
            {"id": "x", "level": "fail", "why": "x", "fix": "y"}]}));
    }

    /// A gateway for many requests: `answer` gets the request's voice and gives the whole reply.
    async fn gateway_of_voices(answer: fn(&str) -> Vec<u8>) -> Gateway {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut b = [0u8; 4096];
                    let voice = loop {
                        let n = s.read(&mut b).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&b[..n]);
                        let t = String::from_utf8_lossy(&buf).to_string();
                        if let Some((_, body)) = t.split_once("\r\n\r\n") {
                            if let Ok(v) = serde_json::from_str::<Value>(body) {
                                break v["voice"].as_str().unwrap_or_default().to_string();
                            }
                        }
                    };
                    let _ = s.write_all(&answer(&voice)).await;
                    tokio::time::sleep(Duration::from_secs(5)).await;
                });
            }
        });
        gw(port)
    }

    fn hosts() -> Vec<Value> {
        vec![
            json!({"device": "2", "name": "小布", "here": false}),
            json!({"device": "1", "name": "小三", "here": true}),
            json!({"device": "3", "name": "高桥", "here": false}),
        ]
    }

    fn no_voice() -> Vec<u8> {
        let body = r#"{"error":{"code":"E-NO-VOICE","message":"还没有声纹"}}"#;
        format!("HTTP/1.1 404 Not Found\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len()).into_bytes()
    }

    fn sound() -> Vec<u8> {
        let mut a = crate::speak_wav::streamed_header(24000);
        a.extend_from_slice(&[0, 1, 2, 3]);
        let mut r = OK_HEAD.to_vec();
        r.extend_from_slice(&chunk(&a));
        r
    }

    #[tokio::test]
    async fn here_first_then_the_first_with_a_voice() {
        let g = gateway_of_voices(|v| if v == "2" { sound() } else { no_voice() }).await;
        let t = try_voices(&g, Ok(hosts()), Instant::now() + Duration::from_secs(10)).await;
        assert!(matches!(&t, Trial::Said { who, .. } if who == "小布"), "{t:?}");
        let g = gateway_of_voices(|_| no_voice()).await;
        assert_eq!(try_voices(&g, Ok(hosts()), Instant::now() + Duration::from_secs(10)).await, Trial::NoVoice);
        assert_eq!(try_voices(&g, Ok(vec![]), Instant::now() + Duration::from_secs(10)).await, Trial::NoVoice);
        let g = gateway_of_voices(|v| if v == "1" { sound() } else { no_voice() }).await;
        assert!(matches!(try_voices(&g, Ok(hosts()), Instant::now() + Duration::from_secs(10)).await, Trial::Said { who, .. } if who == "小三"));
        assert!(matches!(try_voices(&g, Err(f("no_service", "本机的 rApp 服务没有在运行。")), Instant::now()).await, Trial::NoHosts(_)));
    }

    #[tokio::test]
    async fn gather_without_a_gateway_asks_nothing() {
        let d = tempfile::tempdir().unwrap();
        let lines = gather(d.path(), Instant::now() + TOTAL, async {
            if true {
                panic!("the Hosts were asked");
            }
            Ok::<Vec<Value>, Fail>(vec![])
        }).await;
        assert_eq!(lines.iter().map(|l| l.level).collect::<Vec<_>>(), [Level::Fail, Level::Skip, Level::Skip, Level::Skip]);
        assert_eq!(exit_code(&lines), 1);
    }
}
