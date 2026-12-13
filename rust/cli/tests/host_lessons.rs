//! `rapp host lessons` as a process (lesson-used spec §4, the counting rows of its 验收), on a Host directory in a temp dir.

use chrono::{Duration, Local, NaiveDate};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;

fn lessons(home: &Path, dir: &Path, args: &[&str]) -> (i32, String, String) {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(["host", "lessons", "--dir"])
        .arg(dir)
        .args(args)
        .env("RAPP_HOME", home)
        .env("RAPP_LOCAL", home.join("local"))
        .env_remove("RAPP_TERM")
        .env_remove("RAPP_HOST_DIR")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into(), String::from_utf8_lossy(&o.stderr).into())
}

fn line(term: &str, day: NaiveDate, lessons: &[u32]) -> String {
    let at = day.and_hms_opt(12, 0, 0).unwrap().and_local_timezone(Local).unwrap().timestamp_millis();
    let titles: serde_json::Map<String, Value> = lessons.iter().map(|n| (n.to_string(), json!(format!("题{n}")))).collect();
    json!({"at_ms": at, "day": day.format("%Y-%m-%d").to_string(), "term": term, "name": "w", "lessons": lessons, "titles": titles}).to_string()
}

#[test]
fn counts_by_terminal_and_day() {
    let (home, host) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let d = host.path();
    std::fs::write(d.join("rapp-host.json"), "{}").unwrap();
    std::fs::write(d.join("LESSONS.md"), "# 经验\n## 3 三个终端两个日子\n## 4 同一个终端三次\n## 5 三个终端同一天\n## 6 91 天前\n").unwrap();
    let today = Local::now().date_naive();
    let ago = |n: i64| today - Duration::days(n);
    let rows = [
        line("term:pty:a", ago(1), &[3]),
        line("term:pty:b", today, &[3]),
        line("term:pty:c", today, &[3]),
        line("term:pty:d", ago(2), &[4]),
        line("term:pty:d", ago(1), &[4]),
        line("term:pty:d", today, &[4]),
        line("term:pty:e", today, &[5]),
        line("term:pty:f", today, &[5]),
        line("term:pty:g", today, &[5]),
        line("term:pty:h", ago(91), &[6]),
        line("term:pty:i", today, &[]),
        line("term:pty:j", ago(100), &[8]),
    ];
    std::fs::create_dir_all(d.join(".rapp-host")).unwrap();
    std::fs::write(d.join(".rapp-host/used.jsonl"), rows.join("\n") + "\n").unwrap();

    let (code, out, err) = lessons(home.path(), d, &[]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let day = |n: i64| ago(n).format("%Y-%m-%d").to_string();
    let want = format!(
        "3 三个终端两个日子：用到 3 次，2 个日子，最后 {}，够候选\n\
         4 同一个终端三次：用到 1 次，1 个日子，最后 {}\n\
         5 三个终端同一天：用到 3 次，1 个日子，最后 {}\n\
         6 91 天前：用到 1 次，1 个日子，最后 {}，久没用到\n\
         8 （文件里没有了）题8：用到 1 次，1 个日子，最后 {}，久没用到\n\
         一共收了 12 次活，1 次报了「没有」\n",
        day(0),
        day(0),
        day(0),
        day(91),
        day(100)
    );
    assert_eq!(out, want);

    let (code, out, _) = lessons(home.path(), d, &["--json"]);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((v["ok"].clone(), v["ends"].clone(), v["none"].clone()), (json!(true), json!(12), json!(1)));
    assert_eq!(v["rules"], json!({"uses": 3, "days": 2, "demote_days": 90, "ask": true}));
    let of = |n: u32| v["lessons"].as_array().unwrap().iter().find(|c| c["n"] == n).unwrap().clone();
    assert_eq!((of(3)["uses"].clone(), of(3)["days"].clone(), of(3)["candidate"].clone()), (json!(3), json!(2), json!(true)));
    assert_eq!((of(4)["uses"].clone(), of(4)["candidate"].clone()), (json!(1), json!(false)));
    assert_eq!((of(5)["days"].clone(), of(5)["candidate"].clone()), (json!(1), json!(false)));
    assert_eq!((of(6)["stale"].clone(), of(3)["stale"].clone()), (json!(true), json!(false)));
    assert_eq!(of(8)["gone"], json!(true));
}

#[test]
fn not_a_host_directory_is_a_usage_error() {
    let (home, host) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (code, out, err) = lessons(home.path(), host.path(), &[]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("rapp host init"), "{err}");
}
