//! 启动时先接着清（应用锁 Task 5，R5）：清除没做完，service 不往下走，也不碰数据迁移。
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn an_unfinished_wipe_stops_the_start_before_the_data_dir_is_prepared() {
    let home = tempfile::tempdir().unwrap();
    let var = |k: &str| (k == "HOME").then(|| home.path().as_os_str().to_owned());
    let marker_dir = rapp_net::config::platform_config_dir_from(&var, std::env::consts::OS);
    let root = home.path().join("rapp");
    let logs = home.path().join("logs");
    // The old config dir is the platform one; it cannot be emptied (read-only), so the wipe cannot finish.
    std::fs::create_dir_all(&marker_dir).unwrap();
    std::fs::write(marker_dir.join("service.json"), r#"{"name":"OLD"}"#).unwrap();
    let places = serde_json::json!({
        "data_root": root, "marker_dir": marker_dir, "log_dir": logs, "legacy_dir": marker_dir,
    });
    std::fs::write(marker_dir.join("wiping.json"), places.to_string()).unwrap();
    std::fs::set_permissions(&marker_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let probe = std::fs::write(marker_dir.join("probe"), b"");
    if probe.is_ok() {
        // Running as root: the directory cannot be made unwritable, so there is nothing to test here.
        std::fs::set_permissions(&marker_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let out = Command::new(env!("CARGO_BIN_EXE_rapp-service"))
        .env_clear()
        .env("HOME", home.path())
        .env("RAPP_LOG_DIR", &logs)
        .output()
        .unwrap();
    std::fs::set_permissions(&marker_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("清除没做完"));
    // The old identity is still there, the marker stays for the next try, and nothing was prepared.
    assert!(marker_dir.join("service.json").exists());
    assert!(marker_dir.join("wiping.json").exists());
    assert!(!root.exists(), "datadir::prepare must not run");
}
