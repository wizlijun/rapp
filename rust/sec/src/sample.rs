//! A made-up export of the relay's audit shaped like 2026-12-28 (spec §10 item 1), for tests here and in the CLI.
//!
//! iPhoneDuo keeps connecting to an ID that is not there, from the family's public address, in four stretches between
//! 06:12 and 08:03 UTC. The relay of that day locked the device's key and the address's key alike (5 failures, then 1 s
//! doubling to 300 s); between the stretches the phone and Brece M4 got through to a real host, which cleared both
//! keys. PodcastMan, behind the same address, was locked out once in the second stretch.

use crate::time;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const TENANT: &str = "default";
pub const IP: &str = "27.38.10.20";
pub const DUO_ID: &str = "938893344";
pub const M4_ID: &str = "111111111";
pub const POD_ID: &str = "222222222";
/// The ID that is not there any more.
pub const GONE_ID: &str = "512345678";

pub fn fp(c: char) -> String {
    std::iter::repeat_n(c, 64).collect()
}

pub fn duo_fp() -> String {
    format!("93889334{}", &fp('a')[8..])
}

pub fn m4_fp() -> String {
    fp('b')
}

pub fn pod_fp() -> String {
    fp('c')
}

pub struct Sample {
    pub lines: Vec<Value>,
    /// `unknown id` answers iPhoneDuo got.
    pub fails: u64,
    /// The longest lock of the address's key.
    pub max_secs: u64,
    /// Waves of the address's key, counted while making it (spec §4.7).
    pub waves: u32,
}

/// The relay's backoff of that day (`rapp_relay::limits::Backoff`, lock_after 5, max 300 s).
#[derive(Default)]
struct Backoff(HashMap<String, (u32, u64)>);

impl Backoff {
    fn locked(&self, k: &str, now: u64) -> Option<u64> {
        self.0.get(k).and_then(|(_, until)| (*until > now).then(|| until - now))
    }
    fn fail(&mut self, k: &str, now: u64) -> Option<u64> {
        let e = self.0.entry(k.to_string()).or_insert((0, 0));
        e.0 += 1;
        if e.0 < 5 {
            return None;
        }
        let secs = (1u64 << (e.0 - 5).min(32)).min(300);
        e.1 = now + secs;
        Some(secs)
    }
    fn reset(&mut self, k: &str) {
        self.0.remove(k);
    }
}

fn at(t: u64, ev: &str, fields: Value) -> Value {
    let mut v = fields;
    v["t"] = time::format(t).into();
    v["ev"] = ev.into();
    v
}

pub fn today() -> Sample {
    let t0 = time::parse("2026-12-28T06:12:00Z").unwrap_or_default();
    let mut lines = Vec::new();
    let from = |port: u16| format!("{IP}:{port}");
    for (fp, id, port) in [(duo_fp(), DUO_ID, 40001), (m4_fp(), M4_ID, 40002), (pod_fp(), POD_ID, 40003)] {
        lines.push(at(t0 - 3600, "register", json!({"tenant": TENANT, "fp": fp, "id": id, "from": from(port), "via": "quic", "result": "ok"})));
    }
    let mut b = Backoff::default();
    let (duo, m4, pod) = (duo_fp(), m4_fp(), pod_fp());
    let (kd, ki) = (format!("fp:{duo}"), format!("ip:{IP}"));
    let (mut fails, mut max_secs, mut waves) = (0, 0, 0);
    // (start after 06:12, how long the phone keeps trying)
    let stretches = [(0u64, 400u64), (1680, 500), (3780, 900), (5580, 1000)];
    for (n, (start, len)) in stretches.iter().enumerate() {
        let s = t0 + start;
        if n > 0 {
            // The phone reaches a real host, and so does Brece M4: both keys clear.
            for (fp, port, key) in [(&duo, 40001, &kd), (&m4, 40002, &format!("fp:{m4}"))] {
                lines.push(at(s - 60, "connect", json!({"tenant": TENANT, "fp": fp, "from": from(port), "via": "quic", "to": M4_ID, "result": "ok"})));
                b.reset(key);
                b.reset(&ki);
            }
        }
        waves += 1;
        let mut t = s;
        let mut pod_tried = false;
        while t < s + len {
            let lock = [&kd, &ki].iter().filter_map(|k| b.locked(k, t)).max();
            let result = match lock {
                Some(secs) => format!("locked, retry in {secs}s"),
                None => {
                    fails += 1;
                    for k in [&kd, &ki] {
                        let was = b.locked(k, t).is_some();
                        if let Some(secs) = b.fail(k, t) {
                            if k == &ki {
                                max_secs = max_secs.max(secs);
                            }
                            if !was {
                                lines.push(at(t, "lockout", json!({"key": k, "secs": secs})));
                            }
                        }
                    }
                    "unknown id".to_string()
                }
            };
            lines.push(at(t, "connect", json!({"tenant": TENANT, "fp": duo, "from": from(40001), "via": "quic", "to": GONE_ID, "result": result})));
            if n == 1 && !pod_tried {
                if let Some(secs) = b.locked(&ki, t + 1) {
                    pod_tried = true;
                    let r = format!("locked, retry in {secs}s");
                    lines.push(at(t + 1, "connect", json!({"tenant": TENANT, "fp": pod, "from": from(40003), "via": "quic", "to": M4_ID, "result": r})));
                }
            }
            t += 3;
        }
    }
    lines.push(at(t0 + 6600, "connect", json!({"tenant": TENANT, "fp": m4, "from": from(40002), "via": "quic", "to": POD_ID, "result": "ok"})));
    lines.sort_by(|a, b| a["t"].as_str().cmp(&b["t"].as_str()));
    Sample { lines, fails, max_secs, waves }
}

/// The sample as an export file's text: one JSON line each.
pub fn today_text() -> String {
    today().lines.iter().map(|l| format!("{l}\n")).collect()
}

/// The names this machine would know them by.
pub fn names() -> HashMap<String, String> {
    [(DUO_ID, "iPhoneDuo"), (M4_ID, "Brece M4"), (POD_ID, "PodcastMan")].into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}
