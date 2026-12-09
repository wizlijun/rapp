//! What happened to the packs (auth spec §6): `local/auth/log.jsonl`, one line each with the time, what, and which device.
//! Nothing of a pack goes in.

use rapp_wire::Fp;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

const FILE: &str = "log.jsonl";
/// Past this size only the last `KEEP` lines stay: any logged-in device can have a line written by asking.
const MAX: u64 = 512 * 1024;
const KEEP: usize = 1000;

/// `what`: `give`, `take`, `fetch`, `refuse` or `expire`. `fp` is None for this device itself.
pub fn add(auth: &Path, now: u64, what: &str, name: &str, fp: Option<&Fp>) -> anyhow::Result<()> {
    let mut line = json!({"ts": now, "what": what, "device": name});
    if let Some(fp) = fp {
        line["fp"] = json!(fp.short());
    }
    super::store::private_dir(auth)?;
    let path = auth.join(FILE);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
        let text = std::fs::read_to_string(&path)?;
        let lines: Vec<&str> = text.lines().collect();
        let kept = lines[lines.len().saturating_sub(KEEP)..].join("\n") + "\n";
        rapp_net::config::write_private(&path, kept.as_bytes())?;
    }
    if !path.exists() {
        rapp_net::config::write_private(&path, b"")?;
    }
    std::fs::OpenOptions::new().append(true).open(&path)?.write_all(format!("{line}\n").as_bytes())?;
    Ok(())
}

/// The last `n` lines, the oldest first. A device that asked several times with the same answer, and nothing else about it in
/// between, has one line: the last time, with how often in `n`.
pub fn last(auth: &Path, n: usize) -> Vec<Value> {
    let text = std::fs::read_to_string(auth.join(FILE)).unwrap_or_default();
    let mut all: Vec<Option<Value>> = Vec::new();
    let mut latest: HashMap<String, usize> = HashMap::new();
    for mut line in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(Value::is_object) {
        let who = line["fp"].as_str().or(line["device"].as_str()).unwrap_or("").to_string();
        if let Some(before) = latest.insert(who, all.len()).map(|i| &mut all[i]) {
            let same = |b: &Value| b["what"] == line["what"] && (line["what"] == "fetch" || line["what"] == "refuse");
            if before.as_ref().is_some_and(same) {
                let times = before.take().and_then(|b| b["n"].as_u64()).unwrap_or(1);
                line["n"] = json!(times + 1);
            }
        }
        all.push(Some(line));
    }
    let all: Vec<Value> = all.into_iter().flatten().collect();
    all[all.len().saturating_sub(n)..].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device asks at every `run`: that must not push out what its owner did.
    #[test]
    fn asking_again_and_again_is_one_line() {
        let t = tempfile::tempdir().unwrap();
        let (yi, bing) = (Fp([0xab; 32]), Fp([0xcd; 32]));
        add(t.path(), 1, "give", "yi", Some(&yi)).unwrap();
        for ts in 2..200 {
            let (name, fp, what) = if ts % 2 == 0 { ("yi", &yi, "fetch") } else { ("bing", &bing, "refuse") };
            add(t.path(), ts, what, name, Some(fp)).unwrap();
        }
        add(t.path(), 200, "give", "yi", Some(&yi)).unwrap();
        add(t.path(), 201, "fetch", "yi", Some(&yi)).unwrap();
        assert_eq!(last(t.path(), 50), [
            json!({"ts": 1, "what": "give", "device": "yi", "fp": "abababab"}),
            json!({"ts": 198, "what": "fetch", "device": "yi", "fp": "abababab", "n": 99}),
            json!({"ts": 199, "what": "refuse", "device": "bing", "fp": "cdcdcdcd", "n": 99}),
            json!({"ts": 200, "what": "give", "device": "yi", "fp": "abababab"}),
            json!({"ts": 201, "what": "fetch", "device": "yi", "fp": "abababab"}),
        ]);
    }

    #[test]
    fn a_long_log_keeps_its_end() {
        let t = tempfile::tempdir().unwrap();
        let auth = t.path().join("auth");
        add(&auth, 1, "give", "yi", Some(&Fp([0xab; 32]))).unwrap();
        assert_eq!(last(&auth, 50), [json!({"ts": 1, "what": "give", "device": "yi", "fp": "abababab"})]);
        let path = auth.join(FILE);
        let line = format!("{}\n", json!({"ts": 2, "what": "refuse", "device": "x".repeat(100)}));
        std::fs::write(&path, line.repeat(5000)).unwrap();
        add(&auth, 3, "take", "yi", None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), KEEP + 1);
        let end = last(&auth, 2);
        assert_eq!((&end[0]["ts"], &end[1]), (&json!(2), &json!({"ts": 3, "what": "take", "device": "yi"})));
    }
}
