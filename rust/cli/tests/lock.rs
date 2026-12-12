//! `rapp lock` end to end on a throwaway home: the password comes in on stdin.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn rapp(home: &Path, args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("APPDATA", home.join("appdata"))
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("RAPP_HOME", home.join("rapp"))
        .env("RAPP_LOG_DIR", home.join("logs"))
        .env_remove("RAPP_LOCAL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    (o.status.code().unwrap(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

fn home() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let local = t.path().join("rapp/local");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("service.json"), r#"{"id":"123456789"}"#).unwrap();
    t
}

#[test]
fn set_then_status_then_off() {
    let t = home();
    let h = t.path();
    let (code, out, _) = rapp(h, &["lock"], "");
    assert_eq!((code, out.trim()), (0, "这台没有上锁。"));
    let (code, _, err) = rapp(h, &["lock", "set"], "hunter22\nhunter22\n");
    assert_eq!(code, 0, "{err}");
    let (code, out, _) = rapp(h, &["lock"], "");
    assert_eq!((code, out.trim()), (0, "这台有锁，是你自己的电脑。"));
    let (code, out, _) = rapp(h, &["lock", "--json"], "");
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!((v["state"].as_str(), v["owner"].as_str(), v["fails"].as_u64(), v["wait_secs"].as_u64()), (Some("locked"), Some("mine"), Some(0), Some(0)));
    // A wrong password: 4, and it is counted.
    let (code, _, err) = rapp(h, &["lock", "off"], "nope-nope\n");
    assert_eq!(code, 4, "{err}");
    let (_, out, _) = rapp(h, &["lock", "--json"], "");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&out).unwrap()["fails"], 1);
    let (code, out, _) = rapp(h, &["lock", "off"], "hunter22\n");
    assert_eq!((code, out.trim()), (0, "已关掉锁。"));
    let (_, out, _) = rapp(h, &["lock"], "");
    assert_eq!(out.trim(), "这台没有上锁。");
}

#[test]
fn set_twice_asks_the_old_password_and_the_two_new_ones_must_match() {
    let t = home();
    let h = t.path();
    assert_eq!(rapp(h, &["lock", "set"], "hunter22\nhunter23\n").0, 1);
    assert_eq!(rapp(h, &["lock"], "").1.trim(), "这台没有上锁。");
    assert_eq!(rapp(h, &["lock", "set"], "hunter22\nhunter22\n").0, 0);
    assert_eq!(rapp(h, &["lock", "set"], "wrong-old\nnewpass1\nnewpass1\n").0, 4);
    assert_eq!(rapp(h, &["lock", "set"], "hunter22\nnewpass1\nnewpass1\n").0, 0);
    assert_eq!(rapp(h, &["lock", "off"], "newpass1\n").0, 0);
}

#[test]
fn public_on_writes_the_marker_with_the_owner() {
    let t = home();
    let h = t.path();
    assert_eq!(rapp(h, &["lock", "set"], "hunter22\nhunter22\n").0, 0);
    let (code, _, err) = rapp(h, &["lock", "public", "on"], "hunter22\n");
    assert_eq!(code, 0, "{err}");
    let (_, out, _) = rapp(h, &["lock"], "");
    assert_eq!(out.trim(), "这台有锁，是公共电脑。");
    let marker = rapp_net::config::platform_config_dir_from(
        &|k| (k == "HOME" || k == "USERPROFILE").then(|| h.into()).or_else(|| (k == "XDG_CONFIG_HOME").then(|| h.join("xdg").into())).or_else(|| (k == "APPDATA").then(|| h.join("appdata").into())),
        std::env::consts::OS,
    )
    .join("public");
    assert!(marker.is_file(), "{}", marker.display());
    assert_eq!(rapp(h, &["lock", "public", "off"], "hunter22\n").0, 0);
    assert!(!marker.exists());
    assert_eq!(rapp(h, &["lock"], "").1.trim(), "这台有锁，是你自己的电脑。");
}

#[test]
fn no_device_id_is_said_plainly() {
    let t = tempfile::tempdir().unwrap();
    let (code, _, err) = rapp(t.path(), &["lock", "set"], "hunter22\nhunter22\n");
    assert_eq!(code, 1);
    assert!(err.contains("先打开一次 rApp"), "{err}");
}

#[test]
fn bad_usage_is_exit_2() {
    let t = home();
    assert_eq!(rapp(t.path(), &["lock", "public", "maybe"], "").0, 2);
}
