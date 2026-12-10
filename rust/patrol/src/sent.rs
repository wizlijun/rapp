//! What each report key last sent (spec §5 `sent.json`): the same content, delivered last time, is not sent again.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sent {
    /// `MM-DD HH:MM`.
    pub time: String,
    /// Without the time in front.
    pub content: String,
    pub sink: bool,
    /// What the sending said.
    pub result: String,
}

pub type SentMap = BTreeMap<String, Sent>;

pub const FILE: &str = "sent.json";
/// The files of bin/host that `init` takes the keys from.
pub const OLD_FILES: [&str; 3] = ["lab/sent.md", "实验/已发.md", "已发.md"];

/// Whether `key` is to be sent with `content`.
pub fn should_send(map: &SentMap, key: &str, content: &str, force: bool) -> bool {
    force || !map.get(key).is_some_and(|s| s.sink && s.content == content)
}

/// The rows of bin/host's `已发.md`: `key | 时间 | 内容 | 结果`.
pub fn import_md(text: &str) -> SentMap {
    let mut m = SentMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split(" | ").collect();
        if parts.len() < 4 {
            continue;
        }
        let key = parts[0];
        let ok_key = key.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !ok_key {
            continue;
        }
        let result = parts[parts.len() - 1].to_string();
        let sink = result.contains("\"sink\":true");
        m.insert(key.into(), Sent { time: parts[1].into(), content: parts[2..parts.len() - 1].join(" | "), sink, result });
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_start_with_the_new_name() {
        assert_eq!(OLD_FILES, ["lab/sent.md", "实验/已发.md", "已发.md"]);
    }

    #[test]
    fn emit_dedupe_rules() {
        let mut m = SentMap::new();
        assert!(should_send(&m, "patrol", "x", false));
        m.insert("patrol".into(), Sent { time: "t".into(), content: "x".into(), sink: true, result: String::new() });
        assert!(!should_send(&m, "patrol", "x", false));
        assert!(should_send(&m, "patrol", "y", false));
        assert!(should_send(&m, "patrol", "x", true));
        m.get_mut("patrol").unwrap().sink = false;
        assert!(should_send(&m, "patrol", "x", false), "not delivered last time");
    }

    #[test]
    fn imports_bin_host_rows() {
        let md = "# 已发\n\n每个 key 1 行：`key | 发送时间 | 内容 | 打印的结果`。\n\npatrol | 12-10 08:53 | a | b | {\"sink\":true,\"why\":\"queued\"}\ndecide-7 | 12-09 20:43 | 问 | {\"sink\":false}\nBad | x | y | z\n";
        let m = import_md(md);
        assert_eq!(m.keys().collect::<Vec<_>>(), ["decide-7", "patrol"]);
        assert_eq!(m["patrol"].content, "a | b");
        assert!(m["patrol"].sink && !m["decide-7"].sink);
        assert_eq!(m["patrol"].time, "12-10 08:53");
    }
}
