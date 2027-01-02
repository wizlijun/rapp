//! `rapp statusline [--agy]` (AI usage spec §7.2, §7.4): the status-bar command Claude Code (or agy) runs once
//! linked. It records the quota the CLI hands over on stdin to `~/.config/rapp/statusline/<claude|agy>.json`, where the
//! AI usage component reads it, then passes stdin unchanged to the user's own status-bar command (kept beside it in
//! `<claude|agy>.orig.json` when linking) and prints what that prints. The user's command gets 1 s; past that this
//! status line is given up, so the CLI never waits on it. Without one, an empty line.
//!
//! Run in a terminal of rApp (`RAPP_TERM`), it also writes which model and effort the CLI runs on to
//! `~/.config/rapp/statusline/term/<key>.json`, where that terminal's holder reads it for the card's mark (model-tier plan,
//! segment 2).

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(1);

fn dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".config").join("rapp").join("statusline"))
}

/// Two readings of a window whose reset times are this close (seconds) are of the same window.
const SAME_RESET: i64 = 300;

/// How long what a session handed over last is remembered (seconds), and for how many sessions at most.
const SEEN_KEEP: i64 = 2 * 24 * 3600;
const SEEN_MAX: usize = 64;

/// How long a window nobody reports any more is kept past its reset time (seconds).
const KEEP_PAST_RESET: i64 = 7 * 24 * 3600;

/// What is kept of the input: the quota, the model and the time (agy's whole input, whose field names vary).
///
/// Every running CLI runs the status bar, each with the quota of its own last answer: one that sat idle hands over an
/// old reading, and one that has not asked anything yet none at all. So each window keeps, out of `prev` (the record
/// already there) and the input, the newer reading, with when it came (`rapp_read_at`): the later window, and within
/// one window a reading the session has just got (see [`newer`]), else the larger share used. A window the input leaves out stays, read when it
/// was, until a week after its reset: Claude Code drops a window once its reset time passes, and the service shows such
/// a window as 已恢复 rather than losing its row (SF-261212-16).
pub fn record(input: &Value, prev: &Value, agy: bool, now: u64) -> Value {
    let old_at = prev["at"].as_i64().unwrap_or(0);
    let session = session_of(input, agy);
    let last = |scope: &str| session.as_deref().map_or(&Value::Null, |s| &prev["rapp_seen"][s][scope]);
    let rate_limits = merge(&input["rate_limits"], &prev["rate_limits"], old_at, now as i64, last("rate_limits"));
    let mut r = json!({"at": now, "rate_limits": rate_limits, "model": input["model"]});
    let seen = seen_after(&prev["rapp_seen"], session.as_deref(), &input["rate_limits"], if agy { &input["quota"] } else { &Value::Null }, now as i64);
    if !seen.as_object().is_some_and(serde_json::Map::is_empty) {
        r["rapp_seen"] = seen;
    }
    if agy {
        let mut data = input.clone();
        if let Some(obj) = data.as_object_mut() {
            // Every subagent with its whole task, up to some 250 KB, rewritten at each status-bar refresh; nothing reads it.
            obj.remove("subagents");
            let prev_data = &prev["data"];
            let quota = merge(&obj.get("quota").cloned().unwrap_or(Value::Null), &prev_data["quota"], old_at, now as i64, last("quota"));
            if !quota.is_null() {
                obj.insert("quota".into(), quota);
            }
            for k in ["email", "plan_tier"] {
                let has = obj.get(k).and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty());
                if !has {
                    if let Some(old_v) = prev_data.get(k).filter(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())) {
                        obj.insert(k.into(), old_v.clone());
                    }
                }
            }
        }
        r["data"] = data;
    }
    r
}

fn parse_time(v: &Value) -> Option<i64> {
    match v {
        Value::String(s) => chrono::DateTime::parse_from_rfc3339(s).ok().map(|t| t.timestamp()),
        Value::Number(n) => {
            let x = n.as_f64()?;
            Some(if x > 1e12 { (x / 1000.0) as i64 } else { x as i64 })
        }
        _ => None,
    }
}

fn reset_of(w: &Value, at: i64) -> Option<i64> {
    for k in ["resets_at", "reset_at", "reset_time", "resetTime", "resetsAt"] {
        if let Some(t) = parse_time(&w[k]) {
            return Some(t);
        }
    }
    w["resets_in_seconds"].as_i64().or(w["reset_in_seconds"].as_i64()).map(|s| at + s)
}

fn used_of(w: &Value) -> Option<f64> {
    for k in ["used_percentage", "used_percent", "utilization", "usedPercentage", "usedPercent"] {
        if let Some(x) = w[k].as_f64() {
            return Some(x);
        }
    }
    if let Some(f) = w["remaining_fraction"].as_f64().or(w["remainingFraction"].as_f64()) {
        return Some((1.0 - f) * 100.0);
    }
    if let Some(p) = w["remaining_percent"].as_f64().or(w["remainingPercent"].as_f64()) {
        return Some(100.0 - p);
    }
    None
}

/// The session an input is of: agy's conversation (the id its own files give it), Claude Code's session.
fn session_of(input: &Value, agy: bool) -> Option<String> {
    first_str(input, if agy { &["/conversation_id", "/session_id"] } else { &["/session_id"] })
}

/// What of a window is told apart from what the same session handed over before: the share used and the reset.
fn gist(w: &Value, at: i64) -> Value {
    json!({"u": used_of(w), "r": reset_of(w, at)})
}

/// Whether the session handing over `w` has just got it: it handed over something else of that window the time before.
/// A CLI hands over the quota of its own last answer at every refresh of the status bar, so one that sits idle hands over
/// the same old reading again and again; a new one comes only with an answer. A session never seen before (a new
/// terminal, or every one right after this update) has not, until its reading changes.
fn changed(w: &Value, at: i64, last: &Value) -> bool {
    if !last.is_object() {
        return false;
    }
    let used = match (used_of(w), last["u"].as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() > 1e-6,
        (a, b) => a.is_some() != b.is_some(),
    };
    let reset = match (reset_of(w, at), last["r"].as_i64()) {
        (Some(a), Some(b)) => (a - b).abs() > SAME_RESET,
        (a, b) => a.is_some() != b.is_some(),
    };
    used || reset
}

/// What each session handed over last (`rapp_seen`: session → `{"at", "rate_limits": {window: gist}, "quota": {..}}`),
/// with this input's: sessions not heard from in [`SEEN_KEEP`] go, and past [`SEEN_MAX`] the ones heard from longest ago.
fn seen_after(prev: &Value, session: Option<&str>, rate_limits: &Value, quota: &Value, now: i64) -> Value {
    let mut m = prev.as_object().cloned().unwrap_or_default();
    if let Some(s) = session {
        let mut e = m.get(s).filter(|e| e.is_object()).cloned().unwrap_or_else(|| json!({}));
        for (scope, ws) in [("rate_limits", rate_limits), ("quota", quota)] {
            for (k, w) in ws.as_object().into_iter().flatten().filter(|(_, w)| w.is_object()) {
                e[scope][k.as_str()] = gist(w, now);
            }
        }
        e["at"] = json!(now);
        m.insert(s.to_string(), e);
    }
    m.retain(|_, e| e["at"].as_i64().is_some_and(|t| t > now - SEEN_KEEP));
    while m.len() > SEEN_MAX {
        let Some(oldest) = m.iter().min_by_key(|(_, e)| e["at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()) else { break };
        m.remove(&oldest);
    }
    Value::Object(m)
}

/// Whether two readings are of the same window: their resets are within [`SAME_RESET`], or neither says one.
fn same_window(new: &Value, new_at: i64, old: &Value, old_read: i64) -> bool {
    match (reset_of(new, new_at), reset_of(old, old_read)) {
        (Some(n), Some(o)) => (n - o).abs() <= SAME_RESET,
        (None, None) => true,
        _ => false,
    }
}

/// Whether reading `new` of a window is newer than `old`. `fresh`: the session handing it over has just got it
/// ([`changed`]).
///
/// The later window wins. Within one window, a fresh reading wins even when it is lower: the platform can give quota
/// back before the reset (agy-weekly: the week ran out 01-01, Google gave it back 01-02 without moving the reset, and
/// the old rule kept 100% until the reset). Any other reading, which may be an idle CLI's old one, wins only when it is
/// larger (the share used only grows by itself); and not even then over a fresh one (`rapp_fresh`), only when equal,
/// since an idle CLI still holding the share from before the drop is larger.
fn newer(new: &Value, new_at: i64, fresh: bool, old: &Value, old_at: i64) -> bool {
    let old_read = old["rapp_read_at"].as_i64().unwrap_or(old_at);
    match (reset_of(new, new_at), reset_of(old, old_read)) {
        (Some(n), Some(o)) if (n - o).abs() > SAME_RESET => n > o,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        _ if fresh => true,
        _ => match (used_of(new), used_of(old)) {
            (Some(n), Some(o)) if old["rapp_fresh"] == true => (n - o).abs() <= 1e-6,
            (Some(n), Some(o)) => n + 1e-6 >= o,
            _ => true,
        },
    }
}

/// `last`: what the session of this input handed over of these windows before (`rapp_seen`), Null if nothing.
fn merge(new: &Value, old: &Value, old_at: i64, now: i64, last: &Value) -> Value {
    let (new, old) = (new.as_object(), old.as_object());
    if new.is_none() && old.is_none() {
        return Value::Null;
    }
    let mut keys: Vec<&String> = new.into_iter().chain(old).flat_map(|m| m.keys()).collect();
    keys.sort();
    keys.dedup();
    let mut out = serde_json::Map::new();
    for k in keys {
        let n = new.and_then(|m| m.get(k)).filter(|v| v.is_object());
        let o = old.and_then(|m| m.get(k)).filter(|v| v.is_object());
        let kept = |o: &Value| {
            let mut o = o.clone();
            if o.get("rapp_read_at").is_none() {
                o["rapp_read_at"] = json!(old_at);
            }
            o
        };
        let old_read = o.and_then(|v| v["rapp_read_at"].as_i64()).unwrap_or(old_at);
        let fresh = n.is_some_and(|n| changed(n, now, &last[k.as_str()]));
        let w = match (n, o) {
            (Some(n), Some(o)) if !newer(n, now, fresh, o, old_at) => kept(o),
            (Some(n), o) => {
                // A reading that won over a fresh one of the same window without being fresh itself is equal to it.
                let still = o.is_some_and(|o| o["rapp_fresh"] == true && same_window(n, now, o, old_read));
                let mut n = n.clone();
                n["rapp_read_at"] = json!(now);
                match n.as_object_mut() {
                    Some(m) if fresh || still => {
                        m.insert("rapp_fresh".into(), json!(true));
                    }
                    Some(m) => {
                        m.remove("rapp_fresh");
                    }
                    None => {}
                }
                n
            }
            (None, Some(o)) if reset_of(o, old_read).is_some_and(|r| r > now - KEEP_PAST_RESET) => kept(o),
            _ => continue,
        };
        out.insert(k.clone(), w);
    }
    Value::Object(out)
}

/// The key of the terminal `RAPP_TERM` names (`term:pty:<key>`), in either of rapp-term's formats: ten digits, `T` or `G`
/// and two of `0-9A-Z`; or, of an older terminal, 16 lowercase hex characters. None for anything else, so no file lands
/// outside `term/`.
pub fn term_key(v: &str) -> Option<&str> {
    let key = v.strip_prefix("term:pty:")?;
    let b = key.as_bytes();
    let new = b.len() == 13
        && b[..10].iter().all(u8::is_ascii_digit)
        && matches!(b[10], b'T' | b'G')
        && b[11..].iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase());
    let old = b.len() == 16 && b.iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
    (new || old).then_some(key)
}

/// The first of `keys` in `v` that is a string that is not empty.
fn first_str(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.pointer(k)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from))
}

/// What the terminal's own record holds: which model and effort the CLI runs on now, and which of its sessions it is. Claude
/// Code hands over `model.id`, `effort.level` (no effort for a model without one) and `session_id`; agy's field names vary,
/// so several are tried, and a name like `Gemini 4 Neon (High)` goes as it is; its session is `conversation_id`, the id its
/// own files give the session. The session tells the AI usage service which terminal a session runs in when several run the
/// same CLI in the same directory (SF-261213-07). None when the input names no model.
pub fn term_record(input: &Value, agy: bool, now: u64) -> Option<Value> {
    let (model, effort) = if agy {
        (
            first_str(input, &["/model/id", "/model/display_name", "/model/name", "/model", "/model_id", "/modelName"]),
            first_str(input, &["/model/effort", "/effort/level", "/effort", "/reasoning_effort", "/thinking_level"]),
        )
    } else {
        (first_str(input, &["/model/id", "/model"]), first_str(input, &["/effort/level", "/effort"]))
    };
    let session = first_str(input, if agy { &["/conversation_id", "/session_id"] } else { &["/session_id"] });
    let mut r = json!({"at": now, "prog": if agy { "agy" } else { "claude" }, "model": model?});
    if let Some(e) = effort {
        r["effort"] = json!(e);
    }
    if let Some(s) = session {
        r["session"] = json!(s);
    }
    // agy (1.5.28 on): an approval waits, a subagent's too, which its OSC 7501 status may tell as `working` (fb-needs).
    if agy && input["tool_confirmation_pending"] == true {
        r["asks"] = json!(true);
    }
    Some(r)
}

/// Writes the record of the terminal `term` (`RAPP_TERM`) under `dir`; nothing outside a terminal of rApp, or without a model.
fn write_term(dir: &std::path::Path, term: Option<&str>, input: &Value, agy: bool, now: u64) {
    let (Some(key), Some(r)) = (term.and_then(term_key), term_record(input, agy, now)) else { return };
    let _ = write_atomic(&dir.join("term").join(format!("{key}.json")), r.to_string().as_bytes());
}

fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)
}

/// Runs `cmd` through the shell with `input` on its stdin; its stdout if it finished within `wait`.
pub fn pass_on(cmd: &str, input: &[u8], wait: Duration) -> Option<Vec<u8>> {
    let mut child = if cfg!(windows) {
        Command::new("cmd").args(["/C", cmd]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?
    } else {
        Command::new("sh").args(["-c", cmd]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?
    };
    let mut stdin = child.stdin.take()?;
    let data = input.to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let start = Instant::now();
    let out = rx.recv_timeout(wait).ok();
    if out.is_none() || start.elapsed() >= wait {
        let _ = child.kill();
    }
    let _ = child.wait();
    out
}

pub fn run(agy: bool) {
    let mut input = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut input);
    let parsed: Value = serde_json::from_slice(&input).unwrap_or_default();
    let name = if agy { "agy" } else { "claude" };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dir = dir();
    if let Some(d) = &dir {
        if parsed.is_object() {
            let path = d.join(format!("{name}.json"));
            let prev: Value = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let _ = write_atomic(&path, record(&parsed, &prev, agy, now).to_string().as_bytes());
            write_term(d, std::env::var("RAPP_TERM").ok().as_deref(), &parsed, agy, now);
        }
    }
    let orig = dir
        .and_then(|d| std::fs::read(d.join(format!("{name}.orig.json"))).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["command"].as_str().map(String::from))
        .filter(|c| !c.trim().is_empty());
    let shown = orig.and_then(|c| pass_on(&c, &input, WAIT));
    let mut out = std::io::stdout();
    match shown {
        Some(s) => {
            let _ = out.write_all(&s);
        }
        None => {
            let _ = out.write_all(b"\n");
        }
    }
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_quota_and_the_model() {
        let input = json!({"rate_limits":{"five_hour":{"used_percentage":62.0,"resets_at":9}},"model":{"id":"opus"},"transcript_path":"/x"});
        let r = record(&input, &Value::Null, false, 5);
        let mut rl = input["rate_limits"].clone();
        rl["five_hour"]["rapp_read_at"] = json!(5);
        assert_eq!(r, json!({"at":5,"rate_limits":rl,"model":{"id":"opus"}}));
        assert_eq!(record(&input, &Value::Null, true, 5)["data"]["transcript_path"], "/x");
    }

    fn input(five: Option<(f64, i64)>, week: Option<(f64, i64)>) -> Value {
        let w = |x: Option<(f64, i64)>| x.map_or(Value::Null, |(u, r)| json!({"used_percentage": u, "resets_at": r}));
        let mut rl = json!({});
        if five.is_some() {
            rl["five_hour"] = w(five);
        }
        if week.is_some() {
            rl["seven_day"] = w(week);
        }
        json!({"rate_limits": rl})
    }

    #[test]
    fn an_idle_cli_does_not_put_an_old_reading_back() {
        // A busy session at 40%, then an idle one still holding 10% of the same window: 40% stays, read at 100.
        let busy = record(&input(Some((40.0, 9000)), Some((20.0, 90000))), &Value::Null, false, 100);
        let r = record(&input(Some((10.0, 9000)), Some((25.0, 90000))), &busy, false, 160);
        assert_eq!(r["rate_limits"]["five_hour"]["used_percentage"], 40.0);
        assert_eq!(r["rate_limits"]["five_hour"]["rapp_read_at"], 100);
        // The week went up: that one is the newer reading.
        assert_eq!(r["rate_limits"]["seven_day"]["used_percentage"], 25.0);
        assert_eq!(r["rate_limits"]["seven_day"]["rapp_read_at"], 160);
        assert_eq!(r["at"], 160);
    }

    #[test]
    fn a_new_window_wins_even_when_lower() {
        let old = record(&input(Some((90.0, 9000)), None), &Value::Null, false, 100);
        let r = record(&input(Some((3.0, 27000)), None), &old, false, 9100);
        assert_eq!(r["rate_limits"]["five_hour"]["used_percentage"], 3.0);
        // An old window after a new one is the stale one.
        let r = record(&input(Some((90.0, 9000)), None), &r, false, 9200);
        assert_eq!((&r["rate_limits"]["five_hour"]["used_percentage"], &r["rate_limits"]["five_hour"]["rapp_read_at"]), (&json!(3.0), &json!(9100)));
    }

    #[test]
    fn a_cli_with_no_quota_yet_keeps_the_last_one() {
        let old = record(&input(Some((40.0, 9000)), Some((20.0, 90000))), &Value::Null, false, 100);
        let r = record(&json!({"model": {"id": "opus"}}), &old, false, 200);
        assert_eq!(r["rate_limits"]["five_hour"]["used_percentage"], 40.0);
        assert_eq!(r["rate_limits"]["five_hour"]["rapp_read_at"], 100);
        // Past its reset, a window nobody reports any more (Claude Code drops it then) stays, read when it was: the
        // card shows it 已恢复 instead of losing the 5-hour row (SF-261212-16).
        let r = record(&input(None, Some((22.0, 90000))), &old, false, 9500);
        assert_eq!(r["rate_limits"]["five_hour"]["used_percentage"], 40.0, "{r}");
        assert_eq!(r["rate_limits"]["five_hour"]["resets_at"], 9000);
        assert_eq!(r["rate_limits"]["five_hour"]["rapp_read_at"], 100);
        assert_eq!(r["rate_limits"]["seven_day"]["used_percentage"], 22.0);
        // A record from before this change (no rapp_read_at) counts as read at its own `at`.
        let legacy = json!({"at": 50, "rate_limits": {"five_hour": {"used_percentage": 40.0, "resets_at": 9000}}});
        assert_eq!(record(&json!({}), &legacy, false, 60)["rate_limits"]["five_hour"]["rapp_read_at"], 50);
    }

    #[test]
    fn agy_quota_buckets_and_account_survive_an_idle_terminal() {
        let busy_in = json!({
            "conversation_id": "c1",
            "email": "u@example.com",
            "plan_tier": "Google AI Ultra",
            "model": {"id": "Gemini 4 Carbon (High)", "effort": "high"},
            "quota": {
                "gemini-5h": {"remaining_fraction": 0.60, "reset_time": "2026-12-18T12:00:00Z"},
                "gemini-weekly": {"remaining_fraction": 0.45, "reset_time": "2026-12-20T04:00:00Z"},
            }
        });
        let busy = record(&busy_in, &Value::Null, true, 100);
        // An idle agy terminal still holding 0.90 remaining of the same 5h window, or a new terminal with no quota yet:
        let stale_in = json!({
            "model": {"id": "Gemini 4 Neon (High)"},
            "quota": {
                "gemini-5h": {"remaining_fraction": 0.90, "reset_time": "2026-12-18T12:00:00Z"},
            }
        });
        let merged = record(&stale_in, &busy, true, 160);
        assert_eq!(merged["data"]["quota"]["gemini-5h"]["remaining_fraction"], 0.60);
        assert_eq!(merged["data"]["quota"]["gemini-5h"]["rapp_read_at"], 100);
        assert_eq!(merged["data"]["quota"]["gemini-weekly"]["remaining_fraction"], 0.45);
        assert_eq!(merged["data"]["email"], "u@example.com");
        assert_eq!(merged["data"]["plan_tier"], "Google AI Ultra");
    }

    /// agy's input of one terminal (conversation `conv`): the weekly gemini bucket with `left` remaining, resetting at
    /// 2027-01-06T10:09:57Z as on 01-02 (agy-weekly).
    fn agy_week(conv: &str, left: f64) -> Value {
        json!({
            "conversation_id": conv,
            "email": "u@example.com",
            "plan_tier": "Google AI Ultra",
            "model": {"id": "Gemini 4 Neon (High)"},
            "quota": {"gemini-weekly": {"remaining_fraction": left, "reset_time": "2027-01-06T10:09:57Z"}},
        })
    }

    #[test]
    fn a_fresh_reading_lower_in_the_same_window_wins() {
        // 01-01 20:15 the week ran out (0 left). 01-02 07:00 Google gave it back without moving the reset: the same terminal,
        // asking again, now hands over 92.7% left. It is a new reading, not an old one put back.
        let t0 = 1_798_800_000;
        let full = record(&agy_week("c1", 0.0), &Value::Null, true, t0);
        let later = t0 + 5 * 3600;
        let r = record(&agy_week("c1", 0.927), &full, true, later);
        let w = &r["data"]["quota"]["gemini-weekly"];
        assert_eq!((&w["remaining_fraction"], &w["rapp_read_at"]), (&json!(0.927), &json!(later)), "{r}");
    }

    #[test]
    fn an_old_reading_still_does_not_come_back_after_a_drop() {
        let t0 = 1_798_800_000;
        // Before the limit: an agy terminal (c2) last asked at 20% left, then went idle; c1 ran the week out.
        let r = record(&agy_week("c2", 0.20), &Value::Null, true, t0 - 600);
        let r = record(&agy_week("c1", 0.0), &r, true, t0);
        // The week came back: c1 reads 92.7% left.
        let r = record(&agy_week("c1", 0.927), &r, true, t0 + 5 * 3600);
        // The idle c2 keeps handing over its old 20%, and a terminal never seen before hands over 5% left: neither is a new
        // reading of the window, so neither puts the used share back up.
        let r = record(&agy_week("c2", 0.20), &r, true, t0 + 5 * 3600 + 30);
        let r = record(&agy_week("c3", 0.05), &r, true, t0 + 5 * 3600 + 60);
        let w = &r["data"]["quota"]["gemini-weekly"];
        assert_eq!((&w["remaining_fraction"], &w["rapp_read_at"]), (&json!(0.927), &json!(t0 + 5 * 3600)), "{r}");
        // c1 handing the same over again is still that reading, read now.
        let r = record(&agy_week("c1", 0.927), &r, true, t0 + 5 * 3600 + 90);
        assert_eq!(r["data"]["quota"]["gemini-weekly"]["rapp_read_at"], t0 + 5 * 3600 + 90);
        // c3 asks and now reads 90% left: that is new, and it is kept.
        let r = record(&agy_week("c3", 0.90), &r, true, t0 + 5 * 3600 + 120);
        assert_eq!(r["data"]["quota"]["gemini-weekly"]["remaining_fraction"], 0.90, "{r}");
        // And c2, still idle, still does not.
        let r = record(&agy_week("c2", 0.20), &r, true, t0 + 5 * 3600 + 150);
        assert_eq!(r["data"]["quota"]["gemini-weekly"]["remaining_fraction"], 0.90, "{r}");
    }

    #[test]
    fn claude_sessions_are_told_apart_too() {
        let with = |sid: &str, used: f64| {
            let mut v = input(None, Some((used, 90_000)));
            v["session_id"] = json!(sid);
            v
        };
        let r = record(&with("s1", 100.0), &Value::Null, false, 100);
        let r = record(&with("s2", 60.0), &r, false, 110);
        let r = record(&with("s1", 4.0), &r, false, 5000);
        assert_eq!(r["rate_limits"]["seven_day"]["used_percentage"], 4.0, "{r}");
        let r = record(&with("s2", 60.0), &r, false, 5010);
        assert_eq!(r["rate_limits"]["seven_day"]["used_percentage"], 4.0, "{r}");
    }

    #[test]
    fn what_sessions_handed_over_is_kept_for_two_days_and_64_sessions() {
        let mut r = Value::Null;
        for i in 0..70 {
            r = record(&agy_week(&format!("c{i}"), 0.5), &r, true, 1000 + i);
        }
        let seen = r["rapp_seen"].as_object().unwrap();
        assert_eq!(seen.len(), SEEN_MAX, "{r}");
        assert!(seen.contains_key("c69") && !seen.contains_key("c0"));
        let r = record(&agy_week("late", 0.5), &r, true, (1069 + SEEN_KEEP + 1) as u64);
        assert_eq!(r["rapp_seen"].as_object().unwrap().keys().collect::<Vec<_>>(), ["late"], "{r}");
    }

    #[test]
    fn agy_subagents_are_not_kept() {
        let mut input = agy_week("c1", 0.5);
        input["subagents"] = json!([{"model": "Gemini 4 Neon (High)", "name": "research", "role": "x".repeat(20_000), "status": "completed"}]);
        let r = record(&input, &Value::Null, true, 5);
        assert!(r["data"].get("subagents").is_none(), "{r}");
        assert_eq!(r["data"]["email"], "u@example.com");
        assert_eq!(r["data"]["quota"]["gemini-weekly"]["remaining_fraction"], 0.5);
        assert!(r.to_string().len() < 2_000, "{}", r.to_string().len());
    }

    #[test]
    fn term_keys_in_either_format_only() {
        assert_eq!(term_key("term:pty:1796734500T0A"), Some("1796734500T0A"));
        assert_eq!(term_key("term:pty:0123456789abcdef"), Some("0123456789abcdef"));
        for bad in ["1796734500T0A", "term:pty:0123456789ABCDEF", "term:pty:../../x", "term:pty:1796734500X0A", "term:pty:", "term:tmux:0123456789abcdef", "term:pty:0123456789abcdef0"] {
            assert_eq!(term_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_terminal_record_has_the_model_and_effort() {
        let claude = json!({"model": {"id": "claude-opus-5-5", "display_name": "Opus 5.5"}, "effort": {"level": "high"}, "rate_limits": {}});
        assert_eq!(term_record(&claude, false, 7), Some(json!({"at": 7, "prog": "claude", "model": "claude-opus-5-5", "effort": "high"})));
        // No effort object: no effort.
        assert_eq!(term_record(&json!({"model": {"id": "claude-haiku-5-5"}}), false, 7), Some(json!({"at": 7, "prog": "claude", "model": "claude-haiku-5-5"})));
        assert_eq!(term_record(&json!({"rate_limits": {}}), false, 7), None);
        // agy, as it hands it over now, and other shapes.
        let agy = json!({"model": {"id": "Claude Sonnet 5.5 (Medium)", "display_name": "Claude Sonnet 5.5 (Medium)", "effort": "medium"}});
        assert_eq!(term_record(&agy, true, 9), Some(json!({"at": 9, "prog": "agy", "model": "Claude Sonnet 5.5 (Medium)", "effort": "medium"})));
        assert_eq!(term_record(&json!({"model": {"display_name": "Gemini 4 Neon (High)"}}), true, 9).unwrap()["model"], "Gemini 4 Neon (High)");
        assert_eq!(term_record(&json!({"model": "gemini-4-neon-high", "effort": {"level": "high"}}), true, 9).unwrap()["effort"], "high");
        assert_eq!(term_record(&json!({"model": {"id": " "}}), true, 9), None);
    }

    #[test]
    fn the_terminal_record_says_when_agy_waits_for_an_approval() {
        // agy (1.5.28 on): `tool_confirmation_pending` is true while any approval waits, a subagent's too, which its OSC 7501
        // status may tell as `working`.
        let agy = json!({"model": {"id": "Gemini 4 Neon (High)"}, "tool_confirmation_pending": true});
        assert_eq!(term_record(&agy, true, 9).unwrap()["asks"], true);
        for no in [json!({"model": {"id": "m"}, "tool_confirmation_pending": false}), json!({"model": {"id": "m"}})] {
            assert!(term_record(&no, true, 9).unwrap().get("asks").is_none(), "{no}");
        }
        // Claude Code says it in its own status.
        let claude = json!({"model": {"id": "claude-opus-5-5"}, "tool_confirmation_pending": true});
        assert!(term_record(&claude, false, 9).unwrap().get("asks").is_none());
    }

    #[test]
    fn the_terminal_record_says_which_session() {
        let claude = json!({"session_id": "afea976e-6da6-4cdb-a373-dae9632692fa", "model": {"id": "claude-opus-5-5"}});
        assert_eq!(term_record(&claude, false, 7).unwrap()["session"], "afea976e-6da6-4cdb-a373-dae9632692fa");
        // agy: the conversation id, which its own files give the session.
        let agy = json!({"conversation_id": "3ef32f4e", "session_id": "other", "model": {"id": "Gemini 4 Neon (High)"}});
        assert_eq!(term_record(&agy, true, 9).unwrap()["session"], "3ef32f4e");
        assert_eq!(term_record(&json!({"session_id": "s1", "model": {"id": "m"}}), true, 9).unwrap()["session"], "s1");
        // None given: none written.
        assert!(term_record(&json!({"model": {"id": "m"}}), false, 7).unwrap().get("session").is_none());
    }

    #[test]
    fn the_terminal_record_lands_under_term_only_for_a_good_key() {
        let d = tempfile::tempdir().unwrap();
        let input = json!({"model": {"id": "claude-opus-5-5"}, "effort": {"level": "max"}});
        write_term(d.path(), Some("term:pty:1796734500T0A"), &input, false, 5);
        let got: Value = serde_json::from_slice(&std::fs::read(d.path().join("term/1796734500T0A.json")).unwrap()).unwrap();
        assert_eq!(got, json!({"at": 5, "prog": "claude", "model": "claude-opus-5-5", "effort": "max"}));
        // Outside a terminal of rApp, or with a key that is not one: nothing.
        let e = tempfile::tempdir().unwrap();
        write_term(e.path(), None, &input, false, 5);
        write_term(e.path(), Some("term:pty:../x"), &input, false, 5);
        assert!(!e.path().join("term").exists());
    }

    #[cfg(unix)]
    #[test]
    fn passes_stdin_on_and_gives_up_after_the_wait() {
        let out = pass_on("tr a-z A-Z", b"hello", Duration::from_secs(5)).unwrap();
        assert_eq!(out, b"HELLO");
        let t = Instant::now();
        assert!(pass_on("sleep 5", b"", Duration::from_millis(200)).is_none());
        assert!(t.elapsed() < Duration::from_secs(3));
    }
}
