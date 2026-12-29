//! `rapp sec scan --relay-audit` on a made-up export shaped like 2026-12-28 (security check spec §10 item 1): no service,
//! no relay.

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
