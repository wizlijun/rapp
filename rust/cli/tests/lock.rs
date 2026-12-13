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
        .env("RAPP_TEST_NO_KEYCHAIN", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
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
    assert_eq!(
        (code, out.trim()),
        (
            0,
            "这台有锁，是你自己的电脑。\n离开 5 分钟，或 10 分钟没操作，就锁上。"
        )
    );
    let (code, out, _) = rapp(h, &["lock", "--json"], "");
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (
            v["state"].as_str(),
            v["owner"].as_str(),
            v["fails"].as_u64(),
            v["wait_secs"].as_u64(),
            v["lock_after_secs"].as_u64(),
            v["idle_after_secs"].as_u64()
        ),
        (Some("locked"), Some("mine"), Some(0), Some(0), Some(300), Some(600))
    );
    // A wrong password: 4, and it is counted.
    let (code, _, err) = rapp(h, &["lock", "off"], "nope-nope\n");
    assert_eq!(code, 4, "{err}");
    let (_, out, _) = rapp(h, &["lock", "--json"], "");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&out).unwrap()["fails"],
        1
    );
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
    assert_eq!(
        rapp(h, &["lock", "set"], "wrong-old\nnewpass1\nnewpass1\n").0,
        4
    );
    assert_eq!(
        rapp(h, &["lock", "set"], "hunter22\nnewpass1\nnewpass1\n").0,
        0
    );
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
    assert_eq!(
        out.trim(),
        "这台有锁，是公共电脑。\n离开 1 分钟，或 3 分钟没操作，就锁上。"
    );
    let marker = rapp_net::config::platform_config_dir_from(
        &|k| {
            (k == "HOME" || k == "USERPROFILE")
                .then(|| h.into())
                .or_else(|| (k == "XDG_CONFIG_HOME").then(|| h.join("xdg").into()))
                .or_else(|| (k == "APPDATA").then(|| h.join("appdata").into()))
        },
        std::env::consts::OS,
    )
    .join("public");
    assert!(marker.is_file(), "{}", marker.display());
    assert_eq!(rapp(h, &["lock", "public", "off"], "hunter22\n").0, 0);
    assert!(!marker.exists());
    assert_eq!(
        rapp(h, &["lock"], "").1.trim(),
        "这台有锁，是你自己的电脑。\n离开 5 分钟，或 10 分钟没操作，就锁上。"
    );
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

fn marker_dir(h: &Path) -> std::path::PathBuf {
    rapp_net::config::platform_config_dir_from(
        &|k| {
            (k == "HOME" || k == "USERPROFILE")
                .then(|| h.into())
                .or_else(|| (k == "XDG_CONFIG_HOME").then(|| h.join("xdg").into()))
                .or_else(|| (k == "APPDATA").then(|| h.join("appdata").into()))
        },
        std::env::consts::OS,
    )
}

#[test]
fn off_also_clears_the_public_marker() {
    let t = home();
    let h = t.path();
    assert_eq!(rapp(h, &["lock", "set"], "hunter22\nhunter22\n").0, 0);
    assert_eq!(rapp(h, &["lock", "public", "on"], "hunter22\n").0, 0);
    assert!(marker_dir(h).join("public").is_file());
    assert_eq!(rapp(h, &["lock", "off"], "hunter22\n").0, 0);
    assert!(!marker_dir(h).join("public").exists());
}

#[test]
fn the_fifth_wrong_password_on_a_public_device_wipes_it() {
    let t = home();
    let h = t.path();
    assert_eq!(rapp(h, &["lock", "set"], "hunter22\nhunter22\n").0, 0);
    assert_eq!(rapp(h, &["lock", "public", "on"], "hunter22\n").0, 0);
    for _ in 0..4 {
        let (code, _, err) = rapp(h, &["lock", "off"], "wrong-pin\n");
        assert_eq!(code, 4, "{err}");
    }
    assert!(h.join("rapp/local/service.json").exists());
    let (code, out, err) = rapp(h, &["lock", "off"], "wrong-pin\n");
    assert_eq!(code, 4, "{out}{err}");
    assert_eq!(err.trim(), "密码连错 5 次，已清除本机数据");
    assert!(!h.join("rapp/local").exists());
    assert!(
        marker_dir(h).join("public").is_file(),
        "the public marker stays"
    );
    assert!(!marker_dir(h).join("wiping.json").exists());
}

#[test]
fn wipe_yes_with_no_service_wipes_and_says_so() {
    let t = home();
    let h = t.path();
    std::fs::create_dir_all(h.join("rapp/agent")).unwrap();
    std::fs::write(h.join("rapp/agent/keep.md"), "x").unwrap();
    let (code, out, err) = rapp(h, &["wipe", "--yes"], "");
    assert_eq!(
        (code, out.trim()),
        (0, "已清除，下次打开是一台新设备。"),
        "{err}"
    );
    assert!(!h.join("rapp/local").exists());
    assert!(h.join("rapp/agent/keep.md").is_file());
    // Without --yes, anything but "wipe" stops.
    let t = home();
    let (code, _, _) = rapp(t.path(), &["wipe"], "no\n");
    assert_eq!(code, 1);
    assert!(t.path().join("rapp/local/service.json").exists());
    let (code, _, _) = rapp(t.path(), &["wipe", "--json"], "wipe\n");
    assert_eq!(code, 0);
    assert!(!t.path().join("rapp/local").exists());
}

fn wipe_result(h: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(marker_dir(h).join("wipe-result.json")).unwrap()).unwrap()
}

#[test]
fn a_wipe_writes_down_how_it_ended() {
    let t = home();
    let h = t.path();
    assert_eq!(rapp(h, &["wipe", "--yes"], "").0, 0);
    assert_eq!(
        wipe_result(h),
        serde_json::json!({"ok": true, "failures": []})
    );
}

#[test]
fn a_wipe_while_the_app_is_open_deletes_nothing() {
    let t = home();
    let h = t.path();
    let _app = rapp_applock::hublock::hold(&h.join("rapp/local")).unwrap();
    let (code, _, err) = rapp(h, &["wipe", "--yes"], "");
    assert_eq!(code, 1, "{err}");
    assert_eq!(err.trim(), "先退出 rApp 再清除");
    assert!(h.join("rapp/local/service.json").exists());
    assert_eq!(
        wipe_result(h),
        serde_json::json!({"ok": false, "failures": ["先退出 rApp 再清除"]})
    );
}

#[test]
fn set_on_a_public_device_sets_it_up_as_public() {
    let t = home();
    let h = t.path();
    // What a wipe leaves: the public mark, no lock.
    rapp_applock::wipe::set_public(&marker_dir(h), true).unwrap();
    assert_eq!(rapp(h, &["lock", "set"], "hunter22\nhunter22\n").0, 0);
    assert_eq!(
        rapp(h, &["lock"], "").1.trim(),
        "这台有锁，是公共电脑。\n离开 1 分钟，或 3 分钟没操作，就锁上。"
    );
    assert!(marker_dir(h).join("public").is_file());
}

#[test]
fn json_mode_prints_one_object_even_with_a_weak_password_reminder() {
    let t = home();
    let (code, out, err) = rapp(t.path(), &["lock", "set", "--json"], "1234\n1234\n");
    assert_eq!(code, 0, "{err}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["warn"], "这么短的密码容易被试出来");
    assert_eq!(err, "", "nothing else on stderr with --json");
}
