//! Onboarding against a real center service on 127.0.0.1 (onboard spec §9 T2, T3, T4, T8, T10, T13; R4.1, R8.4), with
//! the lines to the Hosts and what other devices keep of them made up.

use super::*;
use crate::outbox::DialErr;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Instant;
use tokio::net::{TcpListener, TcpStream};

/// Reaches whatever address is set, or nothing.
#[derive(Clone, Default)]
struct To(Arc<Mutex<Option<SocketAddr>>>);

impl Dial for To {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        let addr = *self.0.lock().unwrap();
        let Some(addr) = addr else { return Err(DialErr::Down("refused")) };
        TcpStream::connect(addr).await.map(|t| Box::new(t) as rapp_conn::Pipe).map_err(|_| DialErr::Down("refused"))
    }
}

async fn center() -> (To, tokio::task::JoinHandle<anyhow::Result<()>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let h = tokio::spawn(rapp_center::serve_with_log(rapp_center::Config::default(), l, rapp_center::Log::new(|_| {})));
    (To(Arc::new(Mutex::new(Some(addr)))), h)
}

/// The device the owner's round table runs on.
const OWNER: &str = "250068177";
/// 小静, the new Host.
const XIAOJING: &str = "278612169";
const XIAOBU: &str = "183996212";
/// 2026-12-31T10:20:00+09:00, in milliseconds.
const T0: u64 = 1_798_680_000_000;
const HOUR: u64 = 60 * 60 * 1000;
const TAG: &str = "（东家在 Brece M4 的圆桌说）";

fn place(t: &Path, me: &str) -> Place {
    Place { home: t.join(format!("home-{me}")), me: me.into(), host_dir: None }
}

/// The lines to the Hosts, and what other devices keep of them, made up.
struct Fake {
    sent: Mutex<Vec<(String, String)>>,
    answer: Mutex<Delivered>,
    profile: Option<Value>,
    settings: Option<Value>,
    /// The other device does not answer at all.
    hang: bool,
    events: Mutex<Option<Vec<Value>>>,
    /// The center service looked at while a line is sent: the record then, and what a tick of the Host's device would claim.
    peek: Option<To>,
    seen: Mutex<Vec<(Option<Value>, Option<String>)>>,
    /// The center service gone once the line is sent.
    cut: bool,
}

impl Fake {
    fn new(answer: Delivered) -> Fake {
        Fake {
            sent: Mutex::default(),
            answer: Mutex::new(answer),
            profile: Some(json!({"ok": true, "name": "小静", "since": "2026-12-30", "call": "峻哥"})),
            settings: Some(json!({"ok": true, "program": "claude", "soul": {"rev": "r", "levels": {"humor": 4, "candor": 5, "brevity": null}}})),
            hang: false,
            events: Mutex::new(Some(Vec::new())),
            peek: None,
            seen: Mutex::default(),
            cut: false,
        }
    }

    fn sent(&self) -> Vec<(String, String)> {
        self.sent.lock().unwrap().clone()
    }
}

impl Ways for Fake {
    async fn send(&self, device: &str, text: &str) -> Delivered {
        self.sent.lock().unwrap().push((device.into(), text.into()));
        if let Some(p) = &self.peek {
            let rec = rec_of(&doc_of(p, DOC).await, device);
            let claimed = claim(p, device, T0 + 1).await;
            self.seen.lock().unwrap().push((rec, claimed));
            if self.cut {
                *p.0.lock().unwrap() = None;
            }
        }
        *self.answer.lock().unwrap()
    }

    fn line(&self, text: &str) -> String {
        format!("{text}{TAG}")
    }

    async fn profile(&self, _: &str) -> Option<Value> {
        if self.hang {
            std::future::pending::<()>().await;
        }
        self.profile.clone()
    }

    async fn settings(&self, _: &str) -> Option<Value> {
        if self.hang {
            std::future::pending::<()>().await;
        }
        self.settings.clone()
    }

    async fn events(&self) -> Option<Arc<Vec<Value>>> {
        self.events.lock().unwrap().clone().map(Arc::new)
    }

    fn device_name(&self, device: &str) -> Option<String> {
        (device == XIAOJING).then(|| "Studio".to_string())
    }
}

/// 小静's entry in the directory, with a duty, and a service of hers.
async fn who_on(d: &To) {
    let host = json!({"device": XIAOJING, "device_name": "Studio", "name": "小静", "scope": "工作室的那台 Mac",
        "duties": [{"id": "draw", "text": "给各位画定妆稿", "approved": "2026-12-10"}]});
    let svc = json!({"device": XIAOJING, "name": "sketch", "title": "画草图", "does": "按一句话出草图", "runs_in": {"term": "sketch"}, "check": {"term": "sketch"}});
    let mut c = open(d).await.unwrap();
    for (id, rec) in [(rapp_who::host_id(XIAOJING), host), (rapp_who::svc_id(XIAOJING, "sketch"), svc)] {
        assert_eq!(c.put_json(&format!("/who/v1/entry/{id}"), &rec).await.unwrap(), 200, "{id}");
    }
}

/// A card for `device` at `status`, called `name`.
async fn card_on(d: &To, device: &str, name: &str, status: &str) {
    let card = json!({"v": 1, "id": if device == XIAOBU { "hf-xiaobu22" } else { "hf-xiaojing" }, "device": device, "names": [{"name": name}], "status": status,
        "version": 1, "color": "#2F6FB5", "bearing": "安静，眼神直接"});
    let mut c = open(d).await.unwrap();
    try_edit_with(&mut c, FACE_DOC, 1, &|doc| {
        let mut doc = if doc.is_object() { doc } else { json!({"v": 1, "cards": {}}) };
        doc["cards"][card["id"].as_str().unwrap()] = card.clone();
        Ok::<_, ()>(doc)
    })
    .await
    .unwrap()
    .unwrap();
}

/// The voice of `device` put straight on its card (`card_on` first), at `status`.
async fn voice_on(d: &To, device: &str, status: &str) {
    let mut v = json!({"version": 1, "candidates_at": "2026-12-31T11:30:00+09:00", "picked": null, "history": [],
        "candidates": [{"n": 1, "sha256": "aa", "size": 9, "seconds": 8.4, "by": "537063009", "too_close": false, "closest": {"device": XIAOBU, "similarity": 0.41}}]});
    let at = "2026-12-31T12:00:00+09:00";
    if status == "picked" {
        v["picked"] = json!({"n": 1, "sha256": "aa", "at": at, "by": "owner"});
    }
    let mut c = open(d).await.unwrap();
    try_edit_with(&mut c, FACE_DOC, 1, &|mut doc: Value| {
        for card in doc["cards"].as_object_mut().ok_or(())?.values_mut().filter(|c| c["device"] == device) {
            card["voice_round"] = v.clone();
            if status == "picked" {
                card["voice"] = json!({"sha256": "aa", "mime": "audio/wav", "size": 9, "at": at, "by": "owner"});
            }
        }
        Ok::<_, ()>(doc)
    })
    .await
    .unwrap()
    .unwrap();
}

async fn doc_of(d: &To, name: &str) -> Value {
    get_with(&mut open(d).await.unwrap(), name).await.unwrap().1
}

async fn rec(d: &To, device: &str) -> Value {
    rec_of(&doc_of(d, DOC).await, device).unwrap_or_else(|| panic!("no record for {device}"))
}

/// The Host's device delivering its lines: what each line came to, and what went.
struct HostDevice {
    answers: Vec<Delivered>,
    went: Vec<String>,
    /// The line goes, then writing that it went fails.
    lose: bool,
}

impl HostDevice {
    fn new(answers: &[Delivered]) -> HostDevice {
        HostDevice { answers: answers.to_vec(), went: Vec::new(), lose: false }
    }
}

/// What the Host component does once a minute: the lines that wait, then the nudge.
async fn tick_with(d: &To, w: &Fake, me: &str, now_ms: u64, b: &mut HostDevice) -> Option<Value> {
    while let Some(line) = claim(d, me, now_ms).await {
        let a = if b.answers.is_empty() { Delivered::Sent } else { b.answers.remove(0) };
        if !a.went() {
            unclaim(d, me, &line).await;
            return None;
        }
        b.went.push(line.clone());
        if b.lose || !delivered(d, me, &line, now_ms).await {
            return None;
        }
    }
    nudge(d, w, me, now_ms).await
}

#[tokio::test]
async fn start_writes_the_task_and_sends_once() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    who_on(&d).await;
    card_on(&d, XIAOJING, "小静", "draft").await;
    let w = Fake::new(Delivered::Sent);
    let owner = place(t.path(), OWNER);
    let r = start(Some(&d), &w, &owner, &json!({"device": XIAOJING, "note": "活泼一点，别太像小布"}), T0).await;
    assert_eq!((r["ok"].clone(), r["task"]["state"].clone(), r["task"]["want"].clone()), (json!(true), json!("sent"), json!(["face", "voice"])), "{r}");
    assert_eq!(r["task"]["note"], "活泼一点，别太像小布");
    assert_eq!(w.sent(), vec![(XIAOJING.to_string(), ob::START_LINE.to_string())], "told once");

    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["state"].clone(), got["by"].clone(), got["name"].clone(), got["pending"].clone()), (json!("sent"), json!(OWNER), json!("小静"), json!([])), "{got}");
    assert_eq!(got["sent_at_ms"], T0);
    let sheet = got["task"].as_str().unwrap();
    for must in [
        "# 入职任务单：小静（设备 278612169）",
        "- 入职日：2026-12-30　东家怎么称呼：峻哥",
        "  - draw：给各位画定妆稿",
        "  - 画草图（sketch）：按一句话出草图",
        "## 东家补充的\n活泼一点，别太像小布\n",
        "1. **三个长相候选**",
        "参考句：你好，我是小静。",
    ] {
        assert!(sheet.contains(must), "{must}\n---\n{sheet}");
    }

    // The Host reads it on its own device; its component has nothing left to send.
    let host = place(t.path(), XIAOJING);
    let r = task(Some(&d), &host).await;
    assert_eq!((r["ok"].clone(), r["state"].clone(), r["task"].as_str()), (json!(true), json!("sent"), Some(sheet)), "{r}");
    let mut b = HostDevice::new(&[]);
    assert_eq!(tick_with(&d, &w, XIAOJING, T0 + 60_000, &mut b).await, None);
    assert!(b.went.is_empty());
    assert_eq!(task(Some(&d), &place(t.path(), XIAOBU)).await["error"], "no_task", "none for 小布");

    // Three more faces, with the owner's words: kept, and said to the Host.
    let r = again(Some(&d), &w, &owner, &json!({"device": XIAOJING, "which": "face", "words": "头发再短一点"}), T0 + HOUR).await;
    assert_eq!((r["ok"].clone(), r["task"]["state"].clone()), (json!(true), json!("sent")), "{r}");
    assert_eq!(w.sent().last().unwrap().1, "入职：东家要长相再来三个：头发再短一点");
    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["words"][0]["words"].clone(), got["again"]["face"].clone(), got["sent_at_ms"].clone()), (json!("头发再短一点"), json!(at_text(T0 + HOUR)), json!(T0 + HOUR)));
    let long = "字".repeat(ob::NOTE_MAX + 1);
    assert_eq!(again(Some(&d), &w, &owner, &json!({"device": XIAOJING, "which": "voice", "words": long}), T0).await["error"], "usage");
    assert_eq!(again(Some(&d), &w, &owner, &json!({"device": XIAOBU, "which": "voice"}), T0).await["error"], "no_task");
    assert_eq!(start(Some(&d), &w, &owner, &json!({"device": XIAOJING, "note": long}), T0).await["error"], "usage", "a note too long");
    assert_eq!(w.sent().len(), 2, "nothing more said");
}

#[tokio::test]
async fn away_host_is_queued_then_sent_once() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let w = Fake::new(Delivered::Not);
    let r = start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING}), T0).await;
    assert_eq!(r["task"]["state"], "queued", "{r}");
    let line = format!("{}{TAG}", ob::START_LINE);
    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["pending"].clone(), got.get("sent_at_ms")), (json!([{"line": line}]), None), "{got}");
    assert_eq!(got["name"], "Studio", "no card, no entry: the device's name");

    // Still away: it stays.
    let mut b = HostDevice::new(&[Delivered::Not]);
    assert_eq!(tick_with(&d, &w, XIAOJING, T0 + 60_000, &mut b).await, None);
    assert_eq!(rec(&d, XIAOJING).await["state"], "queued");
    // Back: sent, once.
    let mut b = HostDevice::new(&[]);
    tick_with(&d, &w, XIAOJING, T0 + 120_000, &mut b).await;
    tick_with(&d, &w, XIAOJING, T0 + 180_000, &mut b).await;
    assert_eq!(b.went, vec![line.clone()], "once");
    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["state"].clone(), got["pending"].clone(), got["sent_at_ms"].clone()), (json!("sent"), json!([]), json!(T0 + 120_000)), "{got}");

    // Away again when the owner wants three more voices: it waits; it may have gone is gone.
    let r = again(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING, "which": "voice"}), T0 + HOUR).await;
    assert_eq!(r["task"]["state"], "queued", "{r}");
    let mut b = HostDevice::new(&[Delivered::Maybe]);
    tick_with(&d, &w, XIAOJING, T0 + HOUR + 60_000, &mut b).await;
    tick_with(&d, &w, XIAOJING, T0 + HOUR + 120_000, &mut b).await;
    assert_eq!(b.went, vec![format!("入职：东家要声音再来三个{TAG}")]);
    assert_eq!(rec(&d, XIAOJING).await["pending"], json!([]));
}

#[tokio::test]
async fn sealed_card_only_voice() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    card_on(&d, XIAOBU, "小布", "sealed").await;
    let w = Fake::new(Delivered::Sent);
    let r = start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOBU, "only": "face"}), T0).await;
    assert_eq!(r["task"]["want"], json!(["voice"]), "{r}");
    let sheet = rec(&d, XIAOBU).await["task"].as_str().unwrap().to_string();
    assert!(sheet.contains("1. **三段声音候选**") && !sheet.contains("三个长相候选"), "{sheet}");
    assert_eq!(again(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOBU, "which": "face"}), T0).await["error"], "not_wanted");
    assert_eq!(start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOBU, "only": "both"}), T0).await["error"], "usage");
}

#[tokio::test]
async fn show_leaves_out_what_is_not_kept() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let anyone = place(t.path(), XIAOBU);
    let mut w = Fake::new(Delivered::Sent);
    (w.profile, w.settings) = (None, None);
    let s = show(Some(&d), &w, &anyone, XIAOJING).await;
    assert_eq!((s["ok"].clone(), s["name"].clone(), s["params"].clone()), (json!(true), json!("Studio"), json!({})), "{s}");
    assert_eq!(s["face"], json!({"status": "none", "candidates": [], "picked": null}));
    assert_eq!(s["voice"], json!({"status": "none", "candidates": [], "picked": null}));
    assert_eq!(s["task"], json!({"state": "none"}));

    // All rApp keeps: still no introduction, no MCP servers.
    who_on(&d).await;
    card_on(&d, XIAOJING, "小静", "draft").await;
    voice_on(&d, XIAOJING, "candidates").await;
    let w = Fake::new(Delivered::Sent);
    start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING, "note": "活泼一点"}), T0).await;
    *w.events.lock().unwrap() = Some(vec![
        json!({"t": "emit", "id": XIAOJING, "key": "onboard:278612169", "level": "ask", "text": "在等画师（小三不在线）", "eid": "x:e:2"}),
        json!({"t": "emit", "id": XIAOJING, "key": "onboard:278612169", "level": "ask", "text": "开始了", "eid": "x:e:1"}),
    ]);
    let s = show(Some(&d), &w, &anyone, XIAOJING).await;
    let p = &s["params"];
    assert_eq!(p, &json!({"since": "2026-12-30", "call": "峻哥", "soul": {"humor": 4, "candor": 5}, "harness": "claude",
        "duties": [{"id": "draw", "does": "给各位画定妆稿"}], "scope": "工作室的那台 Mac",
        "services": [{"name": "sketch", "title": "画草图", "does": "按一句话出草图"}], "bearing": "安静，眼神直接"}), "{s}");
    assert!(p.get("intro").is_none() && p.get("mcp").is_none());
    assert_eq!((s["name"].clone(), s["face"]["status"].clone()), (json!("小静"), json!("draft")));
    assert_eq!(s["voice"], json!({"status": "candidates", "picked": null,
        "candidates": [{"n": 1, "seconds": 8.4, "too_close": false, "by": "537063009", "closest": {"device": XIAOBU, "similarity": 0.41}}]}));
    assert_eq!(s["task"], json!({"state": "waiting_owner", "at": at_text(T0), "note": "活泼一点", "last_word": "在等画师（小三不在线）"}), "{s}");
}

#[tokio::test]
async fn show_with_the_device_away_is_quick() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    who_on(&d).await;
    let mut w = Fake::new(Delivered::Sent);
    w.hang = true;
    let began = Instant::now();
    let s = show(Some(&d), &w, &place(t.path(), XIAOBU), XIAOJING).await;
    assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
    assert_eq!(s["ok"], true, "{s}");
    for k in ["since", "call", "soul", "harness"] {
        assert!(s["params"].get(k).is_none(), "{k}: {s}");
    }
    assert_eq!(s["params"]["scope"], "工作室的那台 Mac", "what the center service keeps is there");
}

#[tokio::test]
async fn nudge_after_an_hour_once() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let w = Fake::new(Delivered::Sent);
    start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING}), T0).await;
    let mut b = HostDevice::new(&[]);
    assert_eq!(tick_with(&d, &w, XIAOJING, T0 + HOUR - 1, &mut b).await, None, "not yet");
    // No events told: no telling whether the Host spoke, so no nudge.
    *w.events.lock().unwrap() = None;
    assert_eq!(tick_with(&d, &w, XIAOJING, T0 + HOUR, &mut b).await, None);
    *w.events.lock().unwrap() = Some(Vec::new());
    let n = tick_with(&d, &w, XIAOJING, T0 + HOUR, &mut b).await;
    assert_eq!(n, Some(json!({"level": "ask", "text": "入职任务单发出去 60 分钟了，Studio还没有回话。"})));
    assert_eq!(rec(&d, XIAOJING).await["reminded"], true);
    assert_eq!(tick_with(&d, &w, XIAOJING, T0 + 3 * HOUR, &mut b).await, None, "once");

    // A Host that spoke since: none.
    card_on(&d, XIAOBU, "小布", "draft").await;
    start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOBU}), T0).await;
    *w.events.lock().unwrap() = Some(vec![json!({"t": "emit", "id": XIAOBU, "key": "onboard:183996212", "level": "info", "text": "在找画师", "at": T0 / 1000 + 60})]);
    assert_eq!(tick_with(&d, &w, XIAOBU, T0 + 2 * HOUR, &mut b).await, None);
    // What it said before the sheet went is not a word on it.
    *w.events.lock().unwrap() = Some(vec![json!({"t": "emit", "id": XIAOBU, "key": "onboard:183996212", "level": "info", "text": "旧的", "at": T0 / 1000 - 60})]);
    let n = tick_with(&d, &w, XIAOBU, T0 + 2 * HOUR, &mut b).await;
    assert_eq!(n.unwrap()["text"], "入职任务单发出去 60 分钟了，小布还没有回话。");
}

#[tokio::test]
async fn center_down_start_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let w = Fake::new(Delivered::Sent);
    let owner = place(t.path(), OWNER);
    let cmd = json!({"device": XIAOJING, "note": "活泼一点"});
    assert_eq!(start(None::<&To>, &w, &owner, &cmd, T0).await["error"], "no_center");
    let (d, h) = center().await;
    h.abort();
    *d.0.lock().unwrap() = None;
    assert_eq!(start(Some(&d), &w, &owner, &cmd, T0).await["error"], "center_down");
    assert_eq!(again(Some(&d), &w, &owner, &json!({"device": XIAOJING, "which": "face"}), T0).await["error"], "center_down");
    assert_eq!(task(Some(&d), &place(t.path(), XIAOJING)).await["error"], "center_down");
    assert!(w.sent().is_empty(), "nothing said");
    // And what shows is quick, with nothing.
    let s = show(Some(&d), &w, &owner, XIAOJING).await;
    assert_eq!((s["ok"].clone(), s["task"]["state"].clone()), (json!(true), json!("none")), "{s}");
}

/// The Host's ask, as its device posts it to the center service.
async fn ask_on(d: &To, device: &str, n: u64, text: &str) {
    let line = json!({"v": 1, "fp": "f".repeat(64), "epoch": "e1", "n": n, "at": T0 / 1000 + n, "t": "emit", "src": "emit", "id": device,
        "session": "term:pty:host", "level": "ask", "key": ob::key(device), "text": text});
    let r = open(d).await.unwrap().post(&[line]).await.unwrap();
    assert_eq!(r, crate::outbox::send::Posted::Taken);
}

async fn handled(d: &To, eid: &str) -> Value {
    let (_, body) = open(d).await.unwrap().get(PAGE, PAGE_MAX).await.unwrap();
    let page: Value = serde_json::from_slice(&body).unwrap();
    page["events"].as_array().unwrap().iter().find(|e| e["eid"] == eid).unwrap()["handled"].clone()
}

#[tokio::test]
async fn after_pick_marks_the_ask_when_done() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    card_on(&d, XIAOBU, "小布", "sealed").await;
    voice_on(&d, XIAOBU, "candidates").await;
    let w = Fake::new(Delivered::Sent);
    start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOBU}), T0).await;
    ask_on(&d, XIAOBU, 1, "开始找人了").await;
    ask_on(&d, XIAOBU, 2, "我的声音候选好了，请到圆桌挑。").await;
    let newest = format!("{}:e1:2", "f".repeat(64));
    // Candidates, not picked yet: not done, nothing marked.
    assert_eq!(mark_done(&d, XIAOBU).await, Ok(None));
    assert_eq!(handled(&d, &newest).await, Value::Null);
    // Picked: done; the newest marked, the one before left.
    voice_on(&d, XIAOBU, "picked").await;
    assert_eq!(mark_done(&d, XIAOBU).await, Ok(Some(newest.clone())));
    assert_eq!(handled(&d, &newest).await, true);
    assert_eq!(handled(&d, &format!("{}:e1:1", "f".repeat(64))).await, Value::Null);
    // No record, nothing to mark.
    assert_eq!(mark_done(&d, XIAOJING).await, Ok(None));
}

/// A record put straight in for `device`.
async fn rec_on(d: &To, device: &str, rec: Value) {
    let mut c = open(d).await.unwrap();
    try_edit_with(&mut c, DOC, 1, &|doc| Ok::<_, ()>(put_rec(&doc, device, rec.clone()))).await.unwrap().unwrap();
}

#[tokio::test]
async fn a_line_that_went_is_never_sent_again() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let w = Fake::new(Delivered::Not);
    start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING}), T0).await;
    let line = format!("{}{TAG}", ob::START_LINE);
    // It goes, but writing that it went fails: claimed, so the next tick does not send it again.
    let mut b = HostDevice::new(&[]);
    b.lose = true;
    tick_with(&d, &w, XIAOJING, T0 + 60_000, &mut b).await;
    assert_eq!(b.went, vec![line.clone()]);
    assert_eq!(rec(&d, XIAOJING).await["pending"], json!([{"line": line, "claimed_at_ms": T0 + 60_000}]));
    let mut b = HostDevice::new(&[]);
    tick_with(&d, &w, XIAOJING, T0 + 5 * 60_000, &mut b).await;
    assert!(b.went.is_empty(), "claimed a moment ago: being sent");
    // Ten minutes on, the claim is taken for sent.
    tick_with(&d, &w, XIAOJING, T0 + 12 * 60_000, &mut b).await;
    assert!(b.went.is_empty(), "never twice");
    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["pending"].clone(), got["state"].clone(), got["sent_at_ms"].clone()), (json!([]), json!("sent"), json!(T0 + 60_000)), "{got}");

    // A line not taken is let go again, and goes next time.
    again(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING, "which": "face"}), T0 + HOUR).await;
    let mut b = HostDevice::new(&[Delivered::Not]);
    tick_with(&d, &w, XIAOJING, T0 + HOUR + 60_000, &mut b).await;
    assert_eq!(rec(&d, XIAOJING).await["pending"], json!([{"line": format!("入职：东家要长相再来三个{TAG}")}]));
    tick_with(&d, &w, XIAOJING, T0 + HOUR + 120_000, &mut b).await;
    assert_eq!(b.went, vec![format!("入职：东家要长相再来三个{TAG}")]);
    assert_eq!(rec(&d, XIAOJING).await["pending"], json!([]));
}

#[tokio::test]
async fn lines_kept_as_plain_text_still_go() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let _ = t;
    rec_on(&d, XIAOJING, json!({"state": "queued", "want": ["face"], "pending": ["一", "二"]})).await;
    let w = Fake::new(Delivered::Sent);
    let mut b = HostDevice::new(&[]);
    tick_with(&d, &w, XIAOJING, T0, &mut b).await;
    tick_with(&d, &w, XIAOJING, T0 + 60_000, &mut b).await;
    assert_eq!(b.went, ["一", "二"]);
    assert_eq!((rec(&d, XIAOJING).await["pending"].clone(), rec(&d, XIAOJING).await["state"].clone()), (json!([]), json!("sent")));
}

#[tokio::test]
async fn start_writes_the_record_before_it_sends() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let mut w = Fake::new(Delivered::Sent);
    w.peek = Some(d.clone());
    let r = start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING}), T0).await;
    assert_eq!(r["task"]["state"], "sent", "{r}");
    let line = format!("{}{TAG}", ob::START_LINE);
    let seen = w.seen.lock().unwrap().clone();
    let (then, claimed) = &seen[0];
    let then = then.clone().expect("written before it was sent");
    assert_eq!((then["state"].clone(), then["pending"].clone()), (json!("queued"), json!([{"line": line, "claimed_at_ms": T0}])), "{then}");
    assert_eq!(claimed, &None, "the Host's device does not send it too");
    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["state"].clone(), got["pending"].clone(), got["sent_at_ms"].clone()), (json!("sent"), json!([]), json!(T0)));

    // Not taken: let go, queued for the Host's device.
    let mut w = Fake::new(Delivered::Not);
    w.peek = Some(d.clone());
    let r = start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOBU}), T0).await;
    assert_eq!(r["task"]["state"], "queued", "{r}");
    assert_eq!(rec(&d, XIAOBU).await["pending"], json!([{"line": line}]));

    // Three more: the same, written first.
    let mut w = Fake::new(Delivered::Sent);
    w.peek = Some(d.clone());
    let r = again(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING, "which": "voice", "words": "低一点"}), T0 + HOUR).await;
    assert_eq!(r["task"]["state"], "sent", "{r}");
    let (then, claimed) = w.seen.lock().unwrap()[0].clone();
    let then = then.unwrap();
    assert_eq!(then["pending"], json!([{"line": format!("入职：东家要声音再来三个：低一点{TAG}"), "claimed_at_ms": T0 + HOUR}]), "{then}");
    assert_eq!((then["again"]["voice"].clone(), claimed), (json!(at_text(T0 + HOUR)), None));
    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["state"].clone(), got["pending"].clone(), got["sent_at_ms"].clone()), (json!("sent"), json!([]), json!(T0 + HOUR)));
}

#[tokio::test]
async fn a_lost_record_after_the_start_sends_nothing_twice() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let addr = *d.0.lock().unwrap();
    let mut w = Fake::new(Delivered::Sent);
    (w.peek, w.cut) = (Some(d.clone()), true);
    let r = start(Some(&d), &w, &place(t.path(), OWNER), &json!({"device": XIAOJING}), T0).await;
    assert_eq!((r["ok"].clone(), r["task"]["state"].clone()), (json!(true), json!("sent")), "it went: {r}");
    *d.0.lock().unwrap() = addr;
    let w = Fake::new(Delivered::Sent);
    let mut b = HostDevice::new(&[]);
    tick_with(&d, &w, XIAOJING, T0 + 60_000, &mut b).await;
    tick_with(&d, &w, XIAOJING, T0 + 11 * 60_000, &mut b).await;
    assert!(b.went.is_empty(), "{:?}", b.went);
    let got = rec(&d, XIAOJING).await;
    assert_eq!((got["state"].clone(), got["pending"].clone(), got["sent_at_ms"].clone()), (json!("sent"), json!([]), json!(T0)), "{got}");
}

#[tokio::test]
async fn again_after_the_picks() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let owner = place(t.path(), OWNER);
    let w = Fake::new(Delivered::Sent);
    // The face picked: no three more faces through onboarding.
    card_on(&d, XIAOJING, "小静", "picked").await;
    start(Some(&d), &w, &owner, &json!({"device": XIAOJING}), T0).await;
    let r = again(Some(&d), &w, &owner, &json!({"device": XIAOJING, "which": "face"}), T0 + HOUR).await;
    assert_eq!(r["error"], "face_picked", "{r}");
    assert_eq!(w.sent().len(), 1, "nothing said");
    assert!(rec(&d, XIAOJING).await["again"].get("face").is_none());

    // The voice picked, then three more asked: not done until the new one is picked.
    card_on(&d, XIAOBU, "小布", "sealed").await;
    voice_on(&d, XIAOBU, "picked").await;
    start(Some(&d), &w, &owner, &json!({"device": XIAOBU}), T0).await;
    assert_eq!(task(Some(&d), &place(t.path(), XIAOBU)).await["state"], "done");
    let r = again(Some(&d), &w, &owner, &json!({"device": XIAOBU, "which": "voice"}), T0 + 3 * HOUR).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(task(Some(&d), &place(t.path(), XIAOBU)).await["state"], "sent");
}

#[test]
fn the_nudge_is_marked_only_on_the_record_it_was_decided_on() {
    let decided = json!({"state": "sent", "want": ["face"], "sent_at_ms": T0, "reminded": false, "name": "小静"});
    let doc = put_rec(&json!(null), XIAOJING, decided.clone());
    let now = T0 + HOUR;
    let marked = nudged(&doc, XIAOJING, &decided, None, None, now, false).unwrap();
    assert_eq!(rec_of(&marked, XIAOJING).unwrap()["reminded"], true);
    // The owner asked again meanwhile: sent anew, no nudge yet.
    let mut later = decided.clone();
    later["sent_at_ms"] = json!(T0 + HOUR - 1000);
    assert_eq!(nudged(&put_rec(&json!(null), XIAOJING, later), XIAOJING, &decided, None, None, now, false), None);
    let mut once = decided.clone();
    once["reminded"] = json!(true);
    assert_eq!(nudged(&put_rec(&json!(null), XIAOJING, once), XIAOJING, &decided, None, None, now, false), None);
    assert_eq!(nudged(&json!(null), XIAOJING, &decided, None, None, now, false), None, "no record");
}

/// rt-ios-onboard: the owner's phone asks by a `chat` act; each is the command the round-table window's `rapp` sends, with
/// only the fields it takes. Never an owner's token, never a caller: the phone's being paired is what makes it the owner's.
#[test]
fn a_phones_onboarding_is_the_windows_command() {
    let c = |act: &str, args: Value| paired_cmd(act, &args);
    assert_eq!(c("onboard_show", json!({"device": XIAOJING})).unwrap(), json!({"cmd": "host_onboard", "op": "show", "device": XIAOJING}));
    assert_eq!(c("onboard_start", json!({"device": XIAOJING})).unwrap(), json!({"cmd": "host_onboard_start", "device": XIAOJING}));
    assert_eq!(
        c("onboard_start", json!({"device": XIAOJING, "note": "话少，声音低一点", "only": "voice", "owner": "x", "caller": "t1"})).unwrap(),
        json!({"cmd": "host_onboard_start", "device": XIAOJING, "note": "话少，声音低一点", "only": "voice"})
    );
    assert_eq!(c("onboard_start", json!({"device": XIAOJING, "note": "  "})).unwrap(), json!({"cmd": "host_onboard_start", "device": XIAOJING}), "a blank note is none");
    assert_eq!(c("onboard_again", json!({"device": XIAOJING, "which": "face"})).unwrap(), json!({"cmd": "host_onboard_again", "device": XIAOJING, "which": "face"}));
    assert_eq!(
        c("onboard_again", json!({"device": XIAOJING, "which": "voice", "words": "再沉一点"})).unwrap(),
        json!({"cmd": "host_onboard_again", "device": XIAOJING, "which": "voice", "words": "再沉一点"})
    );
    assert_eq!(c("onboard_pick", json!({"device": XIAOJING, "n": 2})).unwrap(), json!({"cmd": "host_face_pick", "device": XIAOJING, "n": 2}));
    assert_eq!(c("onboard_pick", json!({"device": XIAOJING, "n": 3, "voice": true})).unwrap(), json!({"cmd": "host_face_pick", "device": XIAOJING, "n": 3, "voice": true}));
    for (act, args) in [
        ("onboard_show", json!({})),
        ("onboard_show", json!({"device": " "})),
        ("onboard_start", json!({"device": XIAOJING, "note": 3})),
        ("onboard_again", json!({"device": XIAOJING})),
        ("onboard_pick", json!({"device": XIAOJING})),
        ("onboard_pick", json!({"device": XIAOJING, "n": 0})),
        ("onboard_pick", json!({"device": XIAOJING, "n": 10})),
        ("onboard_pick", json!({"device": XIAOJING, "n": "2"})),
        ("onboard_seal", json!({"device": XIAOJING})),
    ] {
        assert_eq!(c(act, args.clone()).unwrap_err()["error"], "usage", "{act} {args}");
    }
    // The IPC's names of these are still the owner's only there: a Host's terminal has no token (T1).
    for cmd in ["host_onboard_start", "host_onboard_again", "host_face_pick"] {
        assert!(crate::ipc::OWNER_ONLY.contains(&cmd), "{cmd}");
    }
}
