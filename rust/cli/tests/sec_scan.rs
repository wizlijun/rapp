//! `rapp sec scan --relay-audit` on a made-up export shaped like 2026-12-28 (security check spec §10 item 1): no service,
//! no relay. Then phase 2's `rapp sec on|status|ls|ok|mine` against a made-up service that gives canned replies.

use rapp_sec::sample::{self, DUO_ID, GONE_ID, IP};
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};

fn rapp(local: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(args)
        .env("RAPP_LOCAL", local)
        .env_remove("RAPP_TERM")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into(), String::from_utf8_lossy(&o.stderr).into())
}

fn setup() -> (tempfile::TempDir, String) {
    let d = tempfile::tempdir().unwrap();
    let local = d.path().join("local");
    std::fs::create_dir_all(&local).unwrap();
    // The names this machine knows the family's devices by.
    let names = serde_json::json!({"names": {
        DUO_ID: {"name": "iPhoneDuo"}, sample::M4_ID: {"name": "Brece M4"}, sample::POD_ID: {"name": "PodcastMan"}
    }});
    std::fs::write(local.join("device-names.json"), names.to_string()).unwrap();
    let file = d.path().join("audit-2026-12-28.jsonl");
    // An export has other lines too: the relay's own, and junk.
    let text = format!("{}{{\"t\":\"2026-12-28T05:00:00.000Z\",\"ev\":\"relay_start\"}}\nnot json\n", sample::today_text());
    std::fs::write(&file, text).unwrap();
    (d, file.to_string_lossy().into_owned())
}

#[test]
fn relay_audit_finds_today() {
    let (d, file) = setup();
    let local = d.path().join("local");
    let (code, out, err) = rapp(&local, &["sec", "scan", "--relay-audit", &file, "--json"]);
    assert_eq!(code, 0, "{out}{err}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["ok"], true);
    let fs = v["findings"].as_array().unwrap();
    assert_eq!(fs.len(), 1, "{v}");
    let f = &fs[0];
    let rules: Vec<&str> = f["rule"].as_array().unwrap().iter().filter_map(|r| r.as_str()).collect();
    assert_eq!(rules, ["L1", "L2"]);
    assert_eq!(f["level"], "中");
    assert_eq!(f["subject"]["id"], DUO_ID);
    assert_eq!(f["subject"]["name"], "iPhoneDuo");
    assert_eq!(f["subject"]["mine"], true);
    assert_eq!(f["target"], GONE_ID);
    let s = sample::today();
    assert_eq!(f["count"], s.fails);
    assert_eq!(f["effect"]["waves"], 4);
    assert_eq!(f["effect"]["max_secs"], s.max_secs);
    assert_eq!(f["effect"]["hit"][0]["name"], "PodcastMan");
    assert!(f["fix"].as_str().unwrap().contains("删掉这个编号"));
    assert_eq!(f["from"]["ip"], IP);

    // In the terminal: the same, in words, with the full address.
    let (code, out, _) = rapp(&local, &["sec", "scan", "--relay-audit", &file]);
    assert_eq!(code, 0);
    for want in ["安全巡检 · 中 · 多半是设置错了", "iPhoneDuo", IP, "4 波", "PodcastMan", GONE_ID] {
        assert!(out.contains(want), "{want}: {out}");
    }
}

#[test]
fn relay_audit_errors_are_plain() {
    let (d, _) = setup();
    let local = d.path().join("local");
    let (code, _, err) = rapp(&local, &["sec", "scan", "--relay-audit", "/nonexistent/file.jsonl"]);
    assert_eq!(code, 1);
    assert!(err.contains("读不了"), "{err}");
    let (code, _, err) = rapp(&local, &["sec", "scan", "--relay-audit", &d.path().join("local/device-names.json").to_string_lossy()]);
    assert_eq!(code, 1);
    assert!(err.contains("没有哪一家"), "{err}");
    let (code, _, _) = rapp(&local, &["sec", "scan", "--since", "3d"]);
    assert_eq!(code, 2, "a bad --since is a usage error");
}

#[test]
fn scan_without_a_service_says_so() {
    let (d, _) = setup();
    let (code, _, err) = rapp(&d.path().join("local"), &["sec", "scan"]);
    assert_eq!(code, 3, "{err}");
}

/// A made-up service at `local/ipc.sock`: answers each connection with the next of `replies` and hands back the
/// commands it was sent (the token line left out).
#[cfg(unix)]
fn serve(local: &Path, replies: Vec<Value>) -> std::thread::JoinHandle<Vec<Value>> {
    use std::io::{BufRead, BufReader, Write};
    std::fs::write(local.join("ipc.token"), "tok").unwrap();
    let l = std::os::unix::net::UnixListener::bind(local.join("ipc.sock")).unwrap();
    std::thread::spawn(move || {
        let mut got = Vec::new();
        for reply in replies {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut token, mut cmd) = (String::new(), String::new());
            r.read_line(&mut token).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&token).unwrap()["token"], "tok");
            r.read_line(&mut cmd).unwrap();
            got.push(serde_json::from_str(&cmd).unwrap());
            (&s).write_all(format!("{reply}\n").as_bytes()).unwrap();
        }
        got
    })
}

#[cfg(unix)]
#[test]
fn on_goes_with_the_owner_token_and_says_who_holds_it() {
    use serde_json::json;
    let (d, _) = setup();
    let local = d.path().join("local");
    std::fs::write(local.join("owner.token"), "own-tok\n").unwrap();
    let held = json!({"ok": false, "error": "held", "summarizer": {"device": "222222222", "name": "PodcastMan"}});
    let status = json!({"ok": true, "on": true, "me": true, "summarizer": {"device": "123456789", "name": "Brece M4"}, "learning": true});
    let srv = serve(&local, vec![held, status]);
    let (code, _, err) = rapp(&local, &["sec", "on", "--every", "6h", "--daily", "08:30"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("现在是 PodcastMan 在查。要换到这台，加 --take"), "{err}");
    let (code, out, err) = rapp(&local, &["sec", "on", "--take", "--json"]);
    assert_eq!(code, 0, "{out}{err}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!((v["ok"].clone(), v["me"].clone()), (json!(true), json!(true)));
    let got = srv.join().unwrap();
    assert_eq!(got[0], json!({"cmd": "sec_on", "every_h": 6, "daily": "08:30", "owner": "own-tok"}));
    assert_eq!(got[1], json!({"cmd": "sec_on", "take": true, "owner": "own-tok"}));
}

#[cfg(unix)]
#[test]
fn status_ls_and_ok_read_the_replies() {
    use serde_json::json;
    let (d, _) = setup();
    let local = d.path().join("local");
    std::fs::write(local.join("owner.token"), "own-tok").unwrap();
    let status = json!({"on": false, "me": false, "summarizer": {"device": "222222222", "name": "PodcastMan"},
        "coverage": ["中继还没升级"], "open": {"high": 1, "medium": 0, "low": 2}});
    let f = |id: &str, level: &str| json!({"id": id, "rule": ["L8"], "level": level, "title": "从没见过的地方连进来",
        "subject": {"fp8": "90b4b70c", "name": "iPhone\u{1b}[2J", "mine": true}, "count": 1, "first": "2026-12-30T01:00:00Z",
        "last": "2026-12-30T01:00:00Z", "evidence": [], "actions": [], "state": "新"});
    let mut ok_status = status.clone();
    ok_status["ok"] = json!(true);
    let srv = serve(
        &local,
        vec![
            ok_status,
            json!({"ok": true, "findings": [f("aaaaaaaaaaaa", "高"), f("bbbbbbbbbbbb", "低")], "allow": [], "status": status}),
            json!({"ok": true, "finding": f("aaaaaaaaaaaa", "高")}),
            json!({"ok": false, "error": "owner only"}),
        ],
    );
    let (code, out, err) = rapp(&local, &["sec", "status"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("安全巡检：PodcastMan 在汇总") && out.contains("没查全：中继还没升级") && out.contains("还没处理：1 件高、0 件中、2 件低"), "{out}");
    let (code, out, err) = rapp(&local, &["sec", "ls", "--level", "高"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("aaaaaaaaaaaa  高") && !out.contains("bbbbbbbbbbbb"), "{out}");
    assert!(!out.contains('\u{1b}'), "a name's control characters stay out of the terminal: {out:?}");
    let (code, out, err) = rapp(&local, &["sec", "ok", "aaaaaaaaaaaa", "--days", "30"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.trim(), "记成正常：aaaaaaaaaaaa，30 天内同样的事不再报");
    let (code, _, err) = rapp(&local, &["sec", "mine", "90b4b70c"]);
    assert_eq!(code, 7, "{err}");
    assert!(err.contains("这件事只能你自己"), "{err}");
    let got = srv.join().unwrap();
    assert_eq!(got[0], json!({"cmd": "sec_status"}));
    assert_eq!(got[1], json!({"cmd": "sec_ls", "level": "高"}));
    assert_eq!(got[2], json!({"cmd": "sec_ok", "id": "aaaaaaaaaaaa", "days": 30, "owner": "own-tok"}));
    assert_eq!(got[3], json!({"cmd": "sec_mine", "fp8": "90b4b70c", "owner": "own-tok"}));
}

#[test]
fn owner_commands_without_the_owner_token_go_nowhere() {
    let (d, _) = setup();
    let local = d.path().join("local");
    // The Host's sandbox reads it as empty.
    std::fs::write(local.join("owner.token"), "").unwrap();
    let (code, out, _) = rapp(&local, &["sec", "off", "--json"]);
    assert_eq!(code, 7, "{out}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["error"], "not_owner");
    // Reading needs no owner token: with no service, it says so.
    let (code, _, _) = rapp(&local, &["sec", "status"]);
    assert_eq!(code, 3);
    let (code, out, _) = rapp(&local, &["sec", "ls", "--level", "high", "--json"]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(serde_json::from_str::<Value>(out.trim()).unwrap()["error"], "usage");
}

#[cfg(unix)]
#[test]
fn revoke_asks_first_and_says_what_the_service_said() {
    use serde_json::json;
    let (d, _) = setup();
    let local = d.path().join("local");
    std::fs::write(local.join("owner.token"), "own-tok").unwrap();
    let srv = serve(
        &local,
        vec![
            json!({"ok": false, "error": "old_relay", "msg": "中继还没升级，吊销不了。请中继管理员升级中继"}),
            json!({"ok": true, "changed": true, "fp": "ab".repeat(32), "msg": "已吊销 Duo。它要重新添加才能再用"}),
        ],
    );
    // Not in a terminal and no --yes: nothing goes to the service.
    let (code, out, _) = rapp(&local, &["sec", "revoke", "Duo", "--json"]);
    assert_ne!(code, 0, "{out}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["error"], "needs_confirm", "{v}");
    assert!(v["message"].as_str().unwrap_or_default().contains("--yes") || out.contains("--yes"), "{out}");
    let (code, _, err) = rapp(&local, &["sec", "revoke", "Duo"]);
    assert_ne!(code, 0);
    assert!(err.contains("--yes"), "{err}");
    let (code, _, err) = rapp(&local, &["sec", "revoke", "Duo", "--yes"]);
    assert_ne!(code, 0);
    assert!(err.contains("中继还没升级，吊销不了"), "{err}");
    let (code, out, err) = rapp(&local, &["sec", "revoke", "938893344", "--yes", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!((v["changed"].clone(), v["fp"].clone()), (json!(true), json!("ab".repeat(32))), "{v}");
    let got = srv.join().unwrap();
    assert_eq!(got, [json!({"cmd": "sec_revoke", "target": "Duo", "owner": "own-tok"}), json!({"cmd": "sec_revoke", "target": "938893344", "owner": "own-tok"})]);
}

#[test]
fn revoke_wants_the_owner_token() {
    let (d, _) = setup();
    let local = d.path().join("local");
    std::fs::write(local.join("owner.token"), "").unwrap();
    let (code, out, _) = rapp(&local, &["sec", "revoke", "Duo", "--yes", "--json"]);
    assert_eq!(code, 7, "{out}");
    assert_eq!(serde_json::from_str::<Value>(out.trim()).unwrap()["error"], "not_owner");
}
