//! Made-up records of terminals that ended: what `saved/` and `hist/` have after some months. The measurements of rapp-testkit
//! use them too, and have no rapp-term to write them with: so this is the files' format, written by hand.

use serde_json::{json, Value};
use std::fmt::Write as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The key of the newest of the records. Its timeline is what a test puts there.
pub fn newest() -> String {
    key(now() / 1000 * 1000)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn key(at: u64) -> String {
    format!("{at}T00")
}

/// Makes `n` of them in the term directory `term`, ten minutes apart. One in ten was cut off.
pub fn make(term: &Path, n: u64) {
    for d in ["saved", "hist"] {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(term.join(d)).unwrap();
    }
    let last = now() / 1000 * 1000;
    for i in 0..n {
        let at = last - i * 600;
        let key = key(at);
        let mut snap = json!({
            "v": 1, "key": key, "name": format!("work-{i}"), "named": i % 2 == 0, "shell": "/bin/zsh",
            "cwd": format!("/Users/somebody/git/project-{}/some/directory", i % 40), "cmd": "claude --continue", "prog": "claude",
            "started": at, "saved": at + 300, "pid": i + 1,
            "first": format!("第 {i} 件事：看一下构建为什么失败，修好以后把测试补上，再跑一遍全部的检查"),
        });
        if i % 10 != 0 {
            snap["end"] = json!({"how": if i % 3 == 0 { "ended" } else { "exited" }, "at": at + 300, "state": "done"});
        }
        std::fs::write(term.join("saved").join(format!("{key}.json")), snap.to_string()).unwrap();
        timeline(term, &key, 10, 10);
    }
}

/// Gives `key` a timeline of `n` lines: in turn a text, a program, and a stop with a screen of `rows` rows.
pub fn timeline(term: &Path, key: &str, n: u64, rows: usize) {
    let at: u64 = key[..10].parse().unwrap();
    let screen = vec!["⏺ 看过了：the build fails as the header is missing; added it, 测试都过了"; rows].join("\n");
    let line = |i: u64| -> Value {
        match i % 3 {
            _ if i == 0 => json!({"t": "open", "at": at}),
            1 => json!({"t": "in", "at": at + i, "src": "text", "text": format!("第 {i} 句：再看一下那个失败的测试")}),
            2 => json!({"t": "prog", "at": at + i, "prog": "claude"}),
            _ => json!({"t": "stop", "at": at + i, "state": "done", "seq": i, "prog": "claude", "text": screen}),
        }
    };
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "{}", line(i)).unwrap();
    }
    std::fs::write(term.join("hist").join(format!("{key}.jsonl")), text).unwrap();
}
