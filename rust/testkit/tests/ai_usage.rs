//! AI usage (AI usage spec 2026-12-01): the component reading a made-up home's Claude Code and Codex logs, its
//! requests on the IPC and between devices, linking Claude's status bar, and being switched off.

mod common;
use common::*;

use rapp_net::line::{read_json, write_json};
use rapp_net::quic::bi;
use rapp_update::fake::FakeRunner;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn now_iso(ago: i64) -> String {
    let t = std::time::SystemTime::now() - Duration::from_secs(ago as u64);
    let secs = t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    // RFC 3339 in UTC without a date library: days since 1970 to a civil date (Howard Hinnant's algorithm).
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

fn jsonl(path: &Path, lines: &[Value]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, lines.iter().map(|l| l.to_string() + "\n").collect::<String>()).unwrap();
}

/// A home where Claude Code worked a few minutes ago and Codex too, with Codex's quota.
fn user_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let msg = |id: &str, ago: i64, out: u64| json!({"type":"assistant","sessionId":"s1","timestamp":now_iso(ago),"cwd":"/w/rapp",
        "requestId":format!("r-{id}"),"message":{"id":id,"model":"claude-opus-5-5","usage":{"input_tokens":1000,"output_tokens":out,
        "cache_creation_input_tokens":0,"cache_read_input_tokens":0}}});
    jsonl(&h.join(".claude/projects/-w-rapp/s1.jsonl"), &[
        json!({"type":"user","sessionId":"s1","timestamp":now_iso(600),"cwd":"/w/rapp","message":{"role":"user","content":"修 relay 断线重连"}}),
        msg("m1", 590, 1000),
        msg("m2", 400, 2000),
    ]);
    let reset = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 3 * 3600;
    jsonl(&h.join(".codex/sessions/2026/12/01/rollout-x-00000000-0000-0000-0000-00000000000c.jsonl"), &[
        json!({"timestamp":now_iso(300),"type":"session_meta","payload":{"id":"c1","cwd":"/w/app"}}),
        json!({"timestamp":now_iso(300),"type":"turn_context","payload":{"model":"gpt-5.3-codex"}}),
        json!({"timestamp":now_iso(290),"type":"event_msg","payload":{"type":"user_message","message":"升级依赖"}}),
        json!({"timestamp":now_iso(280),"type":"event_msg","payload":{"type":"token_count",
            "info":{"total_token_usage":{"input_tokens":2000,"cached_input_tokens":1000,"output_tokens":500,"reasoning_output_tokens":0}},
            "rate_limits":{"primary":{"used_percent":96.0,"window_minutes":300,"resets_at":reset},"plan_type":"plus"}}}),
    ]);
    home
}

async fn service_with_ai(home: &Path, bins: &Path, user: &Path) -> rapp_service::Service {
    rapp_service::Service::start(rapp_service::Opts {
        home: home.to_path_buf(),
        bin_dir: Some(bins.to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.join("logs"),
        runner: Arc::new(FakeRunner::new()),
        update: None,
        data_root: None,
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: Some(rapp_service::AiUsageOpts {
            home: Some(user.to_path_buf()),
            poll: Duration::from_millis(100),
            relay: Some("/opt/rapp/rapp-cli statusline".into()),
        }),
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap()
}

async fn ipc(a: &TestService, cmd: Value) -> Value {
    ipc_once(&a.svc, a.home.path(), cmd).await
}

/// `ai_usage` again until `pred` holds.
async fn snapshot_where(a: &TestService, pred: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = ipc(a, json!({"cmd":"ai_usage"})).await;
        if r["ok"] == true && pred(&r) {
            return r;
        }
        assert!(tokio::time::Instant::now() < deadline, "never: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn start(user: &Path) -> TestService {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    let svc = service_with_ai(home.path(), bins.path(), user).await;
    TestService { id: String::new(), svc, home, bins }
}

fn sub<'a>(snap: &'a Value, p: &str) -> &'a Value {
    snap["subscriptions"].as_array().unwrap().iter().find(|s| s["provider"] == p).unwrap_or_else(|| panic!("no {p}: {snap}"))
}

#[tokio::test]
async fn off_by_default_and_counts_once_on() {
    let user = user_home();
    let a = start(user.path()).await;
    let list = ipc(&a, json!({"cmd":"components"})).await;
    let ai = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "ai_usage").unwrap().clone();
    assert_eq!((&ai["on"], &ai["default"], &ai["name"]), (&json!(false), &json!(false), &json!("AI 用量")), "{list}");
    assert_eq!(ipc(&a, json!({"cmd":"ai_usage"})).await, json!({"ok":false,"error":"component_off","component":"ai_usage"}));

    let r = ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    assert_eq!(r["ok"], true, "{r}");
    let snap = snapshot_where(&a, |s| s["backfilling"] == false && s["today"]["tasks"] == 2).await;
    // Found by their data: both on, plans recognised where they can be.
    assert_eq!(snap["config_detected"], true);
    let codex = sub(&snap, "codex");
    assert_eq!((&codex["plan"], &codex["plan_source"], &codex["level"]), (&json!("chatgpt-plus"), &json!("auto"), &json!("danger")), "{snap}");
    assert_eq!(codex["windows"][0]["kind"], "5h");
    assert_eq!(sub(&snap, "claude")["quota_link"], false);
    let today = &snap["today"];
    // Claude: 2000 input + 3000 output; Codex: 1000 input (after cache) + 500 output, 1000 cache read.
    assert_eq!(today["tokens"], json!({"input":3000,"cache_write":0,"cache_read":1000,"output":3500}), "{today}");
    // Opus 5.5 at $4/$20, gpt-5.3-codex at $1.75/$0.175/$14: all subscriptions, so an equivalent.
    // 0.008 + 0.06 (Claude) + 0.00175 + 0.000175 + 0.007 (Codex).
    let equiv = today["cost"]["equiv"].as_f64().unwrap();
    assert!((equiv - 0.076925).abs() < 0.0002, "{today}");
    assert!(today["cost"].get("real").is_none());
    // Claude's quota needs linking: the component says so.
    let list = ipc(&a, json!({"cmd":"components"})).await;
    let ai = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "ai_usage").unwrap().clone();
    // (agy may be on this machine's PATH too, and then it says the same about agy.)
    assert_eq!(ai["status"], "degraded", "{ai}");
    assert!(ai["reason"].as_str().unwrap().starts_with("Claude 未接入额度"), "{ai}");

    let tasks = ipc(&a, json!({"cmd":"ai_usage_tasks","since":0})).await;
    let list = tasks["tasks"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{tasks}");
    let claude = list.iter().find(|t| t["provider"] == "claude").unwrap();
    assert_eq!((&claude["title"], &claude["project"]), (&json!("修 relay 断线重连"), &json!("rapp")), "{claude}");
    assert!(claude["work_min"].as_f64().unwrap() >= 3.0, "{claude}");
    let daily = ipc(&a, json!({"cmd":"ai_usage_daily","days":7})).await;
    assert_eq!(daily["days"][0]["tasks"], 2, "{daily}");
    // The records are on disk, private.
    let dir = a.home.path().join("components/ai_usage");
    let deadline = tokio::time::Instant::now() + WAIT;
    while !dir.join("tasks.jsonl").exists() {
        assert!(tokio::time::Instant::now() < deadline, "no tasks.jsonl");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn linking_claude_brings_its_quota() {
    let user = user_home();
    std::fs::write(user.path().join(".claude/settings.json"), "{\"model\":\"opus\"}\n").unwrap();
    let a = start(user.path()).await;
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    snapshot_where(&a, |s| s["backfilling"] == false).await;
    let r = ipc(&a, json!({"cmd":"ai_usage_link","provider":"claude","on":true})).await;
    assert_eq!(r["ok"], true, "{r}");
    let settings: Value = serde_json::from_str(&std::fs::read_to_string(user.path().join(".claude/settings.json")).unwrap()).unwrap();
    assert_eq!(settings["statusLine"]["command"], "/opt/rapp/rapp-cli statusline");
    assert_eq!(settings["model"], "opus");
    // What the relay would record.
    let rec = json!({"at": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
        "rate_limits": {"five_hour": {"used_percentage": 62.0, "resets_at": 4102444800u64}}});
    std::fs::create_dir_all(user.path().join(".config/rapp/statusline")).unwrap();
    std::fs::write(user.path().join(".config/rapp/statusline/claude.json"), rec.to_string()).unwrap();
    let snap = snapshot_where(&a, |s| sub(s, "claude")["windows"].as_array().is_some_and(|w| !w.is_empty())).await;
    let claude = sub(&snap, "claude");
    assert_eq!((&claude["quota_link"], &claude["windows"][0]["used_pct"]), (&json!(true), &json!(62.0)), "{claude}");
    let log = wait_log(a.home.path(), "ai_usage_link", |v| v["on"] == true).await;
    assert_eq!(log["by"], "local");
    let r = ipc(&a, json!({"cmd":"ai_usage_link","provider":"claude","on":false})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(std::fs::read_to_string(user.path().join(".claude/settings.json")).unwrap(), "{\"model\":\"opus\"}\n");
}

/// WinMan 01-02: a status bar linked by a program of a Windows version an update took away
/// (`<install>\app-0.15.114\rapp-cli.exe`) is linked again by the service itself, to the relay it writes now; the user's
/// own command is still the one passed on.
#[tokio::test]
async fn a_status_bar_of_a_windows_version_that_is_gone_links_itself_again() {
    let user = user_home();
    let gone = user.path().join("Program Files/rapp/app-0.15.114/rapp-cli.exe");
    let cmd = format!("\"{}\" statusline", gone.display());
    std::fs::write(user.path().join(".claude/settings.json"), json!({"model":"opus","statusLine":{"type":"command","command":cmd}}).to_string()).unwrap();
    std::fs::create_dir_all(user.path().join(".config/rapp/statusline")).unwrap();
    std::fs::write(user.path().join(".config/rapp/statusline/claude.orig.json"), json!({"command":"~/bin/mine"}).to_string()).unwrap();
    let a = start(user.path()).await;
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    let read = || -> Value { serde_json::from_str(&std::fs::read_to_string(user.path().join(".claude/settings.json")).unwrap()).unwrap() };
    let deadline = tokio::time::Instant::now() + WAIT;
    while read()["statusLine"]["command"] != "/opt/rapp/rapp-cli statusline" {
        assert!(tokio::time::Instant::now() < deadline, "never linked again: {}", read());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(read()["model"], "opus");
    let orig: Value = serde_json::from_str(&std::fs::read_to_string(user.path().join(".config/rapp/statusline/claude.orig.json")).unwrap()).unwrap();
    assert_eq!(orig["command"], "~/bin/mine");
}

#[tokio::test]
async fn agy_transcript_subagent_and_quota_link_end_to_end() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let agy = h.join(".gemini/antigravity-cli");
    std::fs::create_dir_all(agy.join("conversations")).unwrap();
    let orig_settings = "{\"statusLine\":{\"type\":\"command\",\"command\":\"/usr/local/bin/agy-bar\"}}\n";
    std::fs::write(agy.join("settings.json"), orig_settings).unwrap();
    std::fs::write(agy.join("conversations/root-conv.db"), b"sqlite").unwrap();
    std::fs::write(agy.join("conversations/sub-conv.db"), b"sqlite").unwrap();

    let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    jsonl(&agy.join("history.jsonl"), &[
        json!({"display":"修复 agy 用量统计","timestamp":now_ms - 500_000,"workspace":"/w/rapp"}),
        json!({"display":"修复 agy 用量统计","timestamp":now_ms - 500_000,"workspace":"/w/rapp","conversationId":"root-conv"}),
        json!({"display":"/model","timestamp":now_ms - 350_000,"workspace":"/w/rapp","conversationId":"root-conv","type":"slash_command"}),
    ]);
    jsonl(&agy.join("brain/root-conv/.system_generated/logs/transcript.jsonl"), &[
        json!({"type":"USER_INPUT","step_index":0,"created_at":now_iso(500),
            "content":"<USER_REQUEST>\n修复 agy 用量统计\n</USER_REQUEST>"}),
        json!({"type":"PLANNER_RESPONSE","step_index":1,"created_at":now_iso(480),
            "model":"Gemini 4 Carbon (High)","input_tokens":10_000,"cache_read_tokens":100_000,"output_tokens":2_000}),
        json!({"type":"CHECKPOINT","step_index":2,"created_at":now_iso(300),
            "input_tokens":5_000,"cache_read_tokens":50_000,"output_tokens":1_000}),
    ]);
    std::fs::create_dir_all(agy.join("brain/sub-conv/.system_generated/messages")).unwrap();
    std::fs::write(
        agy.join("brain/sub-conv/.system_generated/messages/m1.json"),
        json!({"sourceMetadata":{"rootConversationId":"root-conv","parentConversationId":"root-conv"}}).to_string(),
    ).unwrap();
    jsonl(&agy.join("brain/sub-conv/.system_generated/logs/transcript.jsonl"), &[
        json!({"type":"USER_INPUT","step_index":0,"created_at":now_iso(450),"content":"查日志结构"}),
        json!({"type":"PLANNER_RESPONSE","step_index":1,"created_at":now_iso(420),
            "model":"gemini-3-5-flash-lite-medium","input_tokens":4_000,"cache_read_tokens":20_000,"output_tokens":1_000}),
    ]);

    let a = start(h).await;
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    let snap = snapshot_where(&a, |s| s["backfilling"] == false && s["today"]["tasks"] == 1).await;
    let today = &snap["today"];
    assert_eq!(today["tokens"], json!({"input":19_000,"cache_write":0,"cache_read":170_000,"output":4_000}), "{today}");
    // Carbon: 15k*$4 + 150k*$0.20 + 3k*$20 = $0.15; Flash-Lite: 4k*$0.30 + 20k*$0.03 + 1k*$2.50 = $0.0043 -> $0.1543.
    let equiv = today["cost"]["equiv"].as_f64().unwrap();
    assert!((equiv - 0.1543).abs() < 0.0002, "{today}");

    let tasks = ipc(&a, json!({"cmd":"ai_usage_tasks","since":0})).await;
    let list = tasks["tasks"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{tasks}");
    let t = &list[0];
    assert_eq!(
        (&t["id"], &t["title"], &t["project"], &t["subtasks"]),
        (
            &json!("agy:root-conv"),
            &json!("修复 agy 用量统计"),
            &json!("rapp"),
            &json!({"tokens":{"cache_read":20_000,"cache_write":0,"input":4_000,"output":1_000},"usd":0.0043}),
        ),
        "{t}"
    );
    assert!(t["work_min"].as_f64().unwrap() >= 3.0, "{t}");

    let r = ipc(&a, json!({"cmd":"ai_usage_link","provider":"agy","on":true})).await;
    assert_eq!(r["ok"], true, "{r}");
    let settings: Value = serde_json::from_str(&std::fs::read_to_string(agy.join("settings.json")).unwrap()).unwrap();
    assert_eq!(settings["statusLine"]["command"], "/opt/rapp/rapp-cli statusline --agy");

    let now_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let rec = json!({"at": now_s, "data": {
        "email": "dev@example.com",
        "plan_tier": "Google AI Ultra",
        "quota": {
            "gemini-5h": {"label": "Gemini 5h", "remaining_fraction": 0.75, "reset_in_seconds": 7200, "rapp_read_at": now_s},
            "gemini-weekly": {"label": "Gemini Weekly", "remaining_fraction": 0.90, "reset_in_seconds": 300_000, "rapp_read_at": now_s},
        }
    }});
    std::fs::create_dir_all(h.join(".config/rapp/statusline")).unwrap();
    std::fs::write(h.join(".config/rapp/statusline/agy.json"), rec.to_string()).unwrap();

    let snap = snapshot_where(&a, |s| sub(s, "agy")["windows"].as_array().is_some_and(|w| w.len() == 2)).await;
    let agy_sub = sub(&snap, "agy");
    assert_eq!(
        (&agy_sub["quota_link"], &agy_sub["plan"], &agy_sub["plan_source"], &agy_sub["account_hint"]),
        (&json!(true), &json!("google-ai-ultra"), &json!("auto"), &json!("d…@example.com")),
        "{agy_sub}"
    );
    assert!(agy_sub["account"].as_str().is_some_and(|a| !a.is_empty() && !a.contains('@')), "{agy_sub}");
    assert_eq!(agy_sub["windows"][0]["used_pct"], json!(25.0), "{agy_sub}");

    let r = ipc(&a, json!({"cmd":"ai_usage_link","provider":"agy","on":false})).await;
    assert_eq!(r["ok"], true, "{r}");
    let restored: Value = serde_json::from_str(&std::fs::read_to_string(agy.join("settings.json")).unwrap()).unwrap();
    assert_eq!(restored["statusLine"]["command"], "/usr/local/bin/agy-bar");
}

#[tokio::test]
async fn settings_choose_the_subscriptions_and_what_cost_means() {
    let user = user_home();
    let a = start(user.path()).await;
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    snapshot_where(&a, |s| s["backfilling"] == false && s["today"]["tasks"] == 2).await;
    let cfg = json!({"version":1,"currency":"CNY","subscriptions":[
        {"provider":"claude","on":true,"plan":"api"},
        {"provider":"codex","on":false},
        {"provider":"agy","on":false}]});
    let r = ipc(&a, json!({"cmd":"set_component","id":"ai_usage","config":cfg,"rev":0})).await;
    assert_eq!(r["ok"], true, "{r}");
    let snap = snapshot_where(&a, |s| s["currency"] == "CNY" && s["subscriptions"].as_array().is_some_and(|l| l.len() == 1)).await;
    assert_eq!(sub(&snap, "claude")["plan_source"], "user");
    // History stays; Claude's part is money spent now, Codex's still an equivalent by its recognised plan.
    let today = &snap["today"];
    assert!(today["cost"]["real"].as_f64().unwrap() > 0.0, "{today}");
    assert_eq!(snap["per_usd"], 7.1);
    let bad = ipc(&a, json!({"cmd":"set_component","id":"ai_usage","config":{"currency":"EUR"},"rev":1})).await;
    assert!(bad["error"].as_str().unwrap().starts_with("bad config"), "{bad}");
}

#[tokio::test]
async fn watch_follows_and_switching_off_ends_it() {
    let user = user_home();
    let a = start(user.path()).await;
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    snapshot_where(&a, |s| s["backfilling"] == false).await;
    let mut w = Ipc::open(&a.svc, a.home.path()).await;
    let first = w.call(json!({"cmd":"watch_ai_usage"})).await;
    assert_eq!(first["ok"], true, "{first}");
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":false})).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let line = tokio::time::timeout_at(deadline, w.next()).await.expect("a line in time");
        if line["ok"] != true {
            assert_eq!(line, json!({"ok":false,"error":"component_off","component":"ai_usage"}));
            break;
        }
    }
    // The records stay on disk; clearing them is its own action.
    assert!(a.home.path().join("components/ai_usage").exists());
}

#[tokio::test]
async fn tasks_and_linking_take_a_trusted_device() {
    let user = user_home();
    let a = start(user.path()).await;
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    snapshot_where(&a, |s| s["backfilling"] == false).await;
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(req(&conn, json!({"op":"ai_usage"})).await["ok"], true);
    assert_eq!(req(&conn, json!({"op":"ai_usage_daily","days":3})).await["ok"], true);
    assert_eq!(req(&conn, json!({"op":"ai_usage_tasks","since":0})).await, json!({"ok":false,"error":"not supported"}));
    assert_eq!(req(&conn, json!({"op":"ai_usage_link","provider":"claude","on":true})).await, json!({"ok":false,"error":"not supported"}));
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"watch_ai_usage"})).await.unwrap();
    let first = tokio::time::timeout(WAIT, read_json(&mut s)).await.unwrap().unwrap();
    assert_eq!(first["ok"], true);
}

#[tokio::test]
async fn the_hub_follows_a_device_whose_component_is_on() {
    let user = user_home();
    let a = start(user.path()).await;
    let a_id = ipc(&a, json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    let hub_home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start_with_presence(hub_home.path(), a.bins.path(), Duration::from_millis(200));
    hub.send(json!({"cmd":"add_host","id":format!("{a_id}@{}", a_addr(&a.svc)),"password":PASSWORD,"req":1})).await;
    hub_where(&mut hub, "components", |r| r["event"] == "components").await;
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":true})).await;
    let snap = hub_where(&mut hub, "ai_usage", |r| r["event"] == "ai_usage" && r["today"].is_object()).await;
    assert_eq!(snap["id"], a_id.as_str());
    assert!(snap["subscriptions"].is_array(), "{snap}");
    hub.send(json!({"cmd":"ai_usage_daily","id":a_id,"days":3,"req":2})).await;
    let daily = hub_where(&mut hub, "daily", |r| r["req"] == 2).await;
    assert_eq!(daily["event"], "ai_usage_daily", "{daily}");
    // This hub logged in by password: the tasks are not for it.
    hub.send(json!({"cmd":"ai_usage_tasks","id":a_id,"since":0,"req":3})).await;
    let refused = hub_where(&mut hub, "tasks refused", |r| r["req"] == 3).await;
    assert_eq!(refused, json!({"event":"error","error":"not supported","req":3}));
    ipc(&a, json!({"cmd":"set_component","id":"ai_usage","on":false})).await;
    hub_where(&mut hub, "off", |r| r["event"] == "ai_usage" && r["off"] == true).await;
}

async fn hub_where(hub: &mut Hub, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            let r = hub.next().await;
            if pred(&r) {
                return r;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {what} in time"))
}
