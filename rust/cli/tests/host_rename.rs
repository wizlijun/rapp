//! `rapp host rename` as a process, on a Host directory in a temp dir that still has the old Chinese names.

use serde_json::Value;
use std::path::Path;
use std::process::Stdio;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn rename(home: &Path, dir: &Path, args: &[&str]) -> Run {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(["host", "rename", "--dir"])
        .arg(dir)
        .args(args)
        .env("RAPP_HOME", home)
        .env("RAPP_LOCAL", home.join("local"))
        .env_remove("RAPP_TERM")
        .env_remove("RAPP_HOST_DIR")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    Run { code: o.status.code().unwrap_or(-1), stdout: String::from_utf8_lossy(&o.stdout).into(), stderr: String::from_utf8_lossy(&o.stderr).into() }
}

fn put(d: &Path, f: &str, s: &str) {
    let p = d.join(f);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

fn old_host(d: &Path) {
    put(d, "rapp-host.json", r#"{"files": {"decide": "等你定.md", "status": "现状.md", "log": "实验/巡检日志.md"}, "watch": ["巡检清单.md", "CLAUDE.md"]}"#);
    put(d, "CLAUDE.md", "先读 现状.md 和 等你定.md。\n");
    put(d, "等你定.md", "- [ ] 一\n");
    put(d, "现状.md", "- 手上的事：\n");
    put(d, "巡检清单.md", "看终端\n");
    put(d, "实验/巡检日志.md", "日志\n");
    put(d, "实验/监看-A.md", "笔记\n");
}

/// Every file under `d` but `.rapp-host/`, with its bytes.
fn files(d: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, p: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(p).unwrap().flatten() {
            let path = e.path();
            let key = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            if key == ".rapp-host" {
                continue;
            }
            if path.is_dir() {
                out.push((key + "/", Vec::new()));
                walk(root, &path, out);
            } else {
                out.push((key, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut v = Vec::new();
    walk(d, d, &mut v);
    v.sort();
    v
}

#[test]
fn preview_then_yes() {
    let home = tempfile::tempdir().unwrap();
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    old_host(d);
    let before = files(d);
    let r = rename(home.path(), d, &[]);
    assert_eq!(r.code, 0, "{} {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("等你定.md → ASK.md") && r.stdout.contains("实验/监看-A.md → lab/监看-A.md"), "{}", r.stdout);
    assert!(r.stdout.contains("CLAUDE.md：2 处"), "{}", r.stdout);
    assert_eq!(files(d), before, "the preview changes nothing");
    let v: Value = serde_json::from_str(&rename(home.path(), d, &["--json"]).stdout).unwrap();
    assert_eq!((v["ok"].as_bool(), v["done"].as_bool()), (Some(true), Some(false)), "{v}");
    assert!(v["moves"].as_array().unwrap().iter().any(|m| m["from"] == "现状.md" && m["to"] == "STATUS.md"), "{v}");
    assert_eq!(files(d), before);

    let r = rename(home.path(), d, &["--yes"]);
    assert_eq!(r.code, 0, "{} {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("rename-backup-"), "{}", r.stdout);
    assert_eq!(std::fs::read_to_string(d.join("CLAUDE.md")).unwrap(), "先读 STATUS.md 和 ASK.md。\n");
    assert!(d.join("log/patrol.md").is_file() && d.join("lab/监看-A.md").is_file() && !d.join("实验").exists());
    let again = rename(home.path(), d, &["--yes"]);
    assert_eq!(again.code, 0);
    assert!(again.stdout.starts_with("没有要改的"), "{}", again.stdout);
}

#[test]
fn a_conflict_exits_2_and_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    old_host(d);
    put(d, "ASK.md", "新的\n");
    let before = files(d);
    let r = rename(home.path(), d, &["--yes"]);
    assert_eq!(r.code, 2, "{} {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("等你定.md → ASK.md"), "{}", r.stderr);
    assert_eq!(files(d), before);
    let v: Value = serde_json::from_str(&rename(home.path(), d, &["--yes", "--json"]).stdout).unwrap();
    assert_eq!(v["error"], "conflict", "{v}");
    assert_eq!(v["conflicts"][0]["to"], "ASK.md", "{v}");
}

#[test]
fn not_a_host_directory() {
    let home = tempfile::tempdir().unwrap();
    let t = tempfile::tempdir().unwrap();
    let r = rename(home.path(), t.path(), &[]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("rapp host init"), "{}", r.stderr);
}
