//! `rapp sec scan [--since 24h] [--json] [--relay-audit <文件> [--tenant <id>]]` (security check spec 2026-12-28 §5.2,
//! phase 1): what the relay saw of this family, through the rules L1, L2, L4 and A3.
//!
//! Without `--relay-audit` it asks the service (`sec_scan`), which asks the relay. With it, it reads an admin's export
//! of the relay's audit (`rapp-relay audit`, one JSON line each) and runs the rules here: no service, no relay.
//!
//! What it prints names full IP addresses and device names: for this machine's own terminal only.

use crate::out::Out;
use rapp_sec::digest::{from_export, parse_lines, tenant_of, MAX_SINCE_MIN};
use rapp_sec::{scan, time, Known, Report};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long the service has to answer: it asks the relay, page by page.
const WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scan {
    pub since_min: Option<u32>,
    pub json: bool,
    pub relay_audit: Option<PathBuf>,
    pub tenant: Option<String>,
}

/// `30m`, `24h`, `2d` in minutes, at most 48 hours.
pub fn parse_since(s: &str) -> Result<u32, String> {
    let bad = || format!("--since 要写成 30m、24h 或 2d 这样，最多 48h：{s}");
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).ok_or_else(bad)?);
    let n: u32 = n.parse().map_err(|_| bad())?;
    let min = match unit {
        "m" => n,
        "h" => n.checked_mul(60).ok_or_else(bad)?,
        "d" => n.checked_mul(1440).ok_or_else(bad)?,
        _ => return Err(bad()),
    };
    if min == 0 || min > MAX_SINCE_MIN {
        return Err(bad());
    }
    Ok(min)
}

/// The words after `rapp sec`.
pub fn parse(args: &[String]) -> Result<Scan, String> {
    match args.first().map(String::as_str) {
        Some("scan") => {}
        Some(other) => return Err(format!("现在只有 rapp sec scan（不认识 {other}）")),
        None => return Err("用法：rapp sec scan [--since 24h] [--json] [--relay-audit <文件>]".into()),
    }
    let mut s = Scan::default();
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => s.json = true,
            "--since" => s.since_min = Some(parse_since(it.next().ok_or("--since 后面要写多久，比如 24h")?)?),
            "--relay-audit" => s.relay_audit = Some(PathBuf::from(it.next().ok_or("--relay-audit 后面要写导出的审计文件")?)),
            "--tenant" => s.tenant = Some(it.next().ok_or("--tenant 后面要写是哪一家")?.clone()),
            other => return Err(format!("不认识的选项：{other}")),
        }
    }
    if s.tenant.is_some() && s.relay_audit.is_none() {
        return Err("--tenant 只和 --relay-audit 一起用".into());
    }
    Ok(s)
}

/// What this machine knows of the family's devices: the names by ID (the center's list, the hub's hosts) and the
/// fingerprints of the hosts added here.
pub fn known_here(local: &Path) -> Known {
    let read = |f: &str| -> Value { std::fs::read(local.join(f)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() };
    let mut names: HashMap<String, String> = HashMap::new();
    let mut mine: HashSet<String> = HashSet::new();
    for h in read("hosts.json").as_array().into_iter().flatten() {
        if let (Some(id), Some(name)) = (h["id"].as_str(), h["name"].as_str()) {
            names.insert(id.into(), name.into());
        }
        if let Some(fp) = h["fp"].as_str() {
            mine.insert(fp.into());
        }
    }
    if let Some(m) = read("device-names.json")["names"].as_object() {
        for (id, e) in m {
            if let Some(n) = e["name"].as_str() {
                names.insert(id.clone(), n.into());
            }
        }
    }
    Known { names, mine, since: None }
}

/// The report of an export's text. Without `tenant`, an export of several families is read as the one `own_fp` (this
/// machine) is in.
pub fn from_file(text: &str, tenant: Option<&str>, own_fp: Option<&str>, since_min: Option<u32>, known: Known) -> Result<Report, String> {
    let lines = parse_lines(text);
    let mine = match (tenant, own_fp) {
        (None, Some(fp)) => tenant_of(&lines, fp),
        _ => None,
    };
    let (mut d, _) = from_export(&lines, tenant.or(mine.as_deref()))?;
    let mut known = known;
    if let Some(m) = since_min {
        let since = time::now().saturating_sub(u64::from(m) * 60);
        d.keep_since(since);
        known.since = Some(since);
    }
    Ok(scan(&d, &known, "中继审计（管理员导出）"))
}

/// A stored UTC time as this machine's local time.
fn local_time(t: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(t) {
        Ok(d) => d.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string(),
        Err(_) => t.to_string(),
    }
}

pub async fn run(s: Scan) {
    let out = Out { json: s.json };
    let report: Report = match &s.relay_audit {
        Some(path) => {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => out.fail("failed", &format!("读不了 {}：{e}", path.display()), None),
            };
            // This machine's own fingerprint, from the service when it runs: it tells which family is this one.
            let own = match s.tenant {
                Some(_) => None,
                None => crate::ipc::call(json!({"cmd": "status"}), Duration::from_secs(2)).await.ok().and_then(|v| v["fp"].as_str().map(String::from)),
            };
            match from_file(&text, s.tenant.as_deref(), own.as_deref(), s.since_min, known_here(&crate::ipc::local_dir())) {
                Ok(r) => r,
                Err(e) => out.fail("failed", &e, None),
            }
        }
        None => {
            let mut cmd = json!({"cmd": "sec_scan"});
            if let Some(m) = s.since_min {
                cmd["since"] = m.into();
            }
            let v = match crate::ipc::call(cmd, WAIT).await {
                Ok(v) => v,
                Err(crate::ipc::Gone) => out.fail("not_running", crate::NOT_RUNNING, None),
            };
            if v["ok"] != true {
                let e = v["error"].as_str().unwrap_or("服务没有回答");
                let why = if e == "unknown cmd" || e == "unknown command" { "本机的 rApp 服务版本旧，还不会安全巡检" } else { e };
                out.fail("failed", why, None);
            }
            match serde_json::from_value(v["report"].clone()) {
                Ok(r) => r,
                Err(e) => out.fail("failed", &format!("服务的回答看不懂：{e}"), None),
            }
        }
    };
    let text = report.text(&local_time);
    out.ok(serde_json::to_value(&report).unwrap_or_default(), text.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Scan, String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn parse_since_and_flags() {
        assert_eq!(parse_since("30m"), Ok(30));
        assert_eq!(parse_since("24h"), Ok(1440));
        assert_eq!(parse_since("2d"), Ok(2880));
        for bad in ["", "3", "0h", "49h", "3d", "1w", "h", "-1h"] {
            assert!(parse_since(bad).is_err(), "{bad}");
        }
        assert_eq!(p(&["scan"]), Ok(Scan::default()));
        let s = p(&["scan", "--since", "6h", "--json", "--relay-audit", "a.jsonl", "--tenant", "default"]).unwrap();
        assert_eq!(s, Scan { since_min: Some(360), json: true, relay_audit: Some("a.jsonl".into()), tenant: Some("default".into()) });
        assert!(p(&[]).is_err());
        assert!(p(&["on"]).is_err());
        assert!(p(&["scan", "--tenant", "x"]).is_err(), "--tenant alone");
        assert!(p(&["scan", "--nope"]).is_err());
    }

    #[test]
    fn known_here_reads_hosts_and_names() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("hosts.json"), r#"[{"id":"111111111","name":"Brece M4","fp":"bb"},{"id":"2"}]"#).unwrap();
        std::fs::write(d.path().join("device-names.json"), r#"{"names":{"938893344":{"name":"iPhoneDuo"}}}"#).unwrap();
        let k = known_here(d.path());
        assert_eq!(k.names["111111111"], "Brece M4");
        assert_eq!(k.names["938893344"], "iPhoneDuo");
        assert!(k.mine.contains("bb"));
        assert!(known_here(&d.path().join("none")).names.is_empty());
    }

    #[test]
    fn since_cuts_an_export() {
        // The sample is of 2026-12-28; a window of the last hour from now leaves none of it.
        let r = from_file(&rapp_sec::sample::today_text(), None, None, Some(60), Known::default()).unwrap();
        assert!(r.findings.is_empty());
        let r = from_file(&rapp_sec::sample::today_text(), None, None, None, Known::default()).unwrap();
        assert_eq!(r.findings.len(), 1);
    }

    #[test]
    fn own_fingerprint_picks_the_family() {
        let other = r#"{"t":"2026-12-28T06:00:00Z","ev":"connect","tenant":"bbbb","fp":"x","from":"1.1.1.1:1","to":"1","result":"ok"}"#;
        let text = format!("{}{other}\n", rapp_sec::sample::today_text());
        assert!(from_file(&text, None, None, None, Known::default()).is_err(), "two families, none named");
        let r = from_file(&text, None, Some(&rapp_sec::sample::duo_fp()), None, Known::default()).unwrap();
        assert_eq!(r.findings.len(), 1);
        assert!(from_file(&text, Some("bbbb"), None, None, Known::default()).unwrap().findings.is_empty());
    }
}
