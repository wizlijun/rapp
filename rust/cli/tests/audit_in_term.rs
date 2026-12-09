//! `rapp audit` is refused in a rApp terminal (exec-permission spec §4.9), before it reads anything.

use serde_json::Value;

#[test]
fn rapp_audit_is_refused_in_a_rapp_terminal() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(["audit", "--json"])
        .env("RAPP_TERM", "term:pty:00000000000000aa")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["error"], "in_term", "{v}");
}

#[test]
fn there_is_no_trust_open() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli")).args(["trust", "open", "read-only"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("全局设置 › 放行"), "{out:?}");
}
