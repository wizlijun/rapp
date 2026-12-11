//! `rapp host install` as a process: the rules that keep the Host off rApp's local/ name the local/ this rapp itself
//! uses (`RAPP_LOCAL` first, review M3), and settings it cannot read are said, not a failure (review I1).

use serde_json::Value;
use std::path::Path;
use std::process::Stdio;

fn install(home: &Path, local: &Path, dir: &Path) -> (i32, Value) {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(["host", "install", "--harness", "claude", "--json", "--dir"])
        .arg(dir)
        .env("RAPP_HOME", home)
        .env("RAPP_LOCAL", local)
        .env_remove("RAPP_TERM")
        .env_remove("RAPP_HOST_DIR")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), serde_json::from_slice(&o.stdout).unwrap_or(Value::Null))
}

#[test]
fn rules_name_the_local_dir_rapp_uses() {
    let t = tempfile::tempdir().unwrap();
    let (home, local, dir) = (t.path().join("home"), t.path().join("elsewhere/local"), t.path().join("host"));
    std::fs::create_dir_all(&dir).unwrap();
    let (code, v) = install(&home, &local, &dir);
    assert_eq!(code, 0, "{v}");
    let s: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(".claude/settings.json")).unwrap()).unwrap();
    assert_eq!(s["sandbox"]["filesystem"]["denyRead"][0], Value::String(local.display().to_string()));
    assert_eq!(v["warnings"], serde_json::json!([]));
    std::fs::write(dir.join(".claude/settings.json"), "{broken").unwrap();
    let (code, v) = install(&home, &local, &dir);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["warnings"].as_array().map(Vec::len), Some(1), "{v}");
}
