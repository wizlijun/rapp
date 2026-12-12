//! 启动时先接着清（应用锁 Task 5，R5）：清除没做完，service 不往下走，也不碰数据迁移。
#![cfg(unix)]

use rapp_applock::wipe::Places;
use rapp_service::startup_prelude;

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
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("清除没做完"));
    // The old identity is still there, the marker stays for the next try, and nothing was prepared.
    assert!(marker_dir.join("service.json").exists());
    assert!(marker_dir.join("wiping.json").exists());
    assert!(!root.exists(), "datadir::prepare must not run");
}

fn marked(home: &std::path::Path) -> (Places, std::path::PathBuf) {
    let p = Places {
        data_root: home.join("root"),
        marker_dir: home.join("conf"),
        log_dir: home.join("logs"),
        legacy_dir: home.join("old"),
    };
    std::fs::create_dir_all(&p.marker_dir).unwrap();
    std::fs::create_dir_all(&p.legacy_dir).unwrap();
    std::fs::write(p.legacy_dir.join("service.json"), r#"{"name":"OLD"}"#).unwrap();
    std::fs::write(
        p.marker_dir.join("wiping.json"),
        serde_json::to_vec(&p).unwrap(),
    )
    .unwrap();
    let marker = p.marker_dir.join("wiping.json");
    (p, marker)
}

#[test]
fn a_cut_short_wipe_is_finished_before_the_data_dir_is_prepared() {
    let home = tempfile::tempdir().unwrap();
    let (p, marker) = marked(home.path());
    std::fs::write(p.legacy_dir.join("hosts.json"), "[]").unwrap();
    startup_prelude(&p.marker_dir, &p.data_root, &p.legacy_dir).unwrap();
    // Had `prepare` run first it would have copied the old files into the new root, where no wipe deletes them
    // (see `without_a_marker_the_old_files_are_migrated`): they are gone from both places.
    for f in ["service.json", "hosts.json"] {
        assert!(!p.legacy_dir.join(f).exists(), "{f} left in the old dir");
        assert!(
            !p.data_root.join("local").join(f).exists(),
            "{f} copied into the new root"
        );
    }
    assert!(!marker.exists());
    assert!(
        p.data_root.is_dir(),
        "the data dir is prepared once the wipe is done"
    );
}

#[test]
fn an_unfinished_wipe_is_an_error_and_prepares_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (p, marker) = marked(home.path());
    // A marker that cannot be read as one: the wipe cannot go on.
    std::fs::write(&marker, b"{broken").unwrap();
    let e = startup_prelude(&p.marker_dir, &p.data_root, &p.legacy_dir).unwrap_err();
    assert!(format!("{e:#}").contains("清除没做完"), "{e:#}");
    assert!(p.legacy_dir.join("service.json").exists());
    assert!(marker.exists());
    assert!(!p.data_root.exists());
}

/// What makes the ordering test above mean something: without a marker, `prepare` does copy the old files over.
#[test]
fn without_a_marker_the_old_files_are_migrated() {
    let home = tempfile::tempdir().unwrap();
    let (p, marker) = marked(home.path());
    std::fs::write(p.legacy_dir.join("hosts.json"), "[]").unwrap();
    std::fs::remove_file(&marker).unwrap();
    startup_prelude(&p.marker_dir, &p.data_root, &p.legacy_dir).unwrap();
    assert!(p.data_root.join("local").join("service.json").exists());
    assert!(p.data_root.join("local").join("hosts.json").exists());
}

#[test]
fn no_marker_just_prepares() {
    let home = tempfile::tempdir().unwrap();
    startup_prelude(
        &home.path().join("conf"),
        &home.path().join("root"),
        &home.path().join("old"),
    )
    .unwrap();
    assert!(home.path().join("root").is_dir());
}
