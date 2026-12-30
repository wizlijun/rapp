//! What the security check tells the owner (spec 2026-12-28-rapp-security-patrol-design §6.2, §6.3): an emit for each
//! finding that is new or got to 高, with the count only, and a push to the phones' lock screens; 「安全巡检停了」 when
//! the engine failed two cycles in a row; and the morning line of yesterday's counts, in the Host's daily report when
//! this device has a Host that sends one, else on its own (`sec-daily`).
//!
//! What is said never carries an IP address, a device name, a fingerprint or a finding's id: only counts and the
//! level (spec §6.6). Not even a finding's id: its emit's key is `sec-<alias>`, a random alias kept per finding (an id is
//! a hash of the rule, the address range and the day, which the center service could guess back). When each was told
//! and the aliases are kept in `local/sec/sent.json` (`{"<finding id>": <unix seconds>, "sec-down": …, "sec-daily": …,
//! "alias": {"<finding id>": "<12 hex digits>"}}`).

use crate::sec::ledger;
use crate::state::State;
use rapp_sec::crew::Crew;
use rapp_sec::finding::{Finding, HIGH, MEDIUM};
use rand::Rng;
use rapp_sec::{time, Allow, Book, Merged};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

const SENT: &str = "sent.json";
/// What the engine writes of its state (the `sec_status` answer): `on` and `me` are read here.
pub const STATUS: &str = "status.json";
pub const FINDINGS: &str = "findings.jsonl";
pub const ALLOW: &str = "allow.json";
const DAY: u64 = 86_400;
/// The same finding is reminded at most once this often until it is handled (spec §6.2).
pub const AGAIN_SECS: u64 = DAY;
/// Failed cycles in a row that make 「安全巡检停了」.
pub const DOWN_AT: u32 = 2;
pub const KEY_DOWN: &str = "sec-down";
pub const KEY_DAILY: &str = "sec-daily";
pub const DOWN_TEXT: &str = "安全巡检停了";
/// What is told is forgotten after this long (the book keeps a finding 90 days).
const KEEP_SECS: u64 = 90 * DAY;

/// `sent.json`: when each was told, and the alias each finding is told by.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sent {
    #[serde(default)]
    alias: BTreeMap<String, String>,
    #[serde(flatten)]
    at: BTreeMap<String, u64>,
}

impl Sent {
    #[cfg(test)]
    fn new() -> Sent {
        Sent::default()
    }

    fn get(&self, key: &str) -> Option<&u64> {
        self.at.get(key)
    }

    fn contains_key(&self, key: &str) -> bool {
        self.at.contains_key(key)
    }

    fn insert(&mut self, key: String, at: u64) {
        self.at.insert(key, at);
    }

    fn remove(&mut self, key: &str) {
        self.at.remove(key);
    }

    /// The alias finding `id` is told by, if it was.
    fn alias(&self, id: &str) -> Option<&str> {
        self.alias.get(id).map(String::as_str)
    }

    /// The alias finding `id` is told by: a new random one the first time.
    fn alias_of(&mut self, id: &str) -> String {
        self.alias.entry(id.to_string()).or_insert_with(|| format!("{:012x}", rand::rng().random::<u64>() & 0xffff_ffff_ffff)).clone()
    }
}

fn load_sent(dir: &Path) -> Sent {
    std::fs::read(dir.join(SENT)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_sent(dir: &Path, sent: &mut Sent, now: u64) {
    sent.at.retain(|_, at| at.saturating_add(KEEP_SECS) > now);
    let at = &sent.at;
    sent.alias.retain(|id, _| at.contains_key(id) || at.contains_key(&mid_key(id)));
    let Ok(text) = serde_json::to_vec(sent) else { return };
    let _ = std::fs::create_dir_all(dir);
    let tmp = dir.join("sent.json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join(SENT));
    }
}

/// 「安全巡检：有 N 件要你看（高）」.
pub fn ask_text(n: u32) -> String {
    format!("安全巡检：有 {n} 件要你看（高）")
}

fn body(level: &str, key: &str, text: &str) -> Value {
    json!({"t": "emit", "src": "sec", "level": level, "key": key, "text": text})
}

/// The emits for what a merge brought, and the count to push when there are any: each finding that is new or got
/// worse, is 高, is not handled, is not quiet (「30 天别报」) and was not told within `AGAIN_SECS`. Marks them told.
pub(crate) fn plan_after(sent: &mut Sent, m: &Merged, book: &Book, now: u64) -> (Vec<Value>, Option<u32>) {
    let n = book.open().high;
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for id in m.new.iter().chain(&m.raised) {
        if seen.contains(&id.as_str()) {
            continue;
        }
        seen.push(id);
        let Some(f) = book.get(id) else { continue };
        if f.level != HIGH || matches!(f.state.as_str(), "正常" | "已处理") {
            continue;
        }
        if f.quiet_until.as_deref().and_then(time::parse).is_some_and(|t| t > now) {
            continue;
        }
        if sent.get(id).is_some_and(|at| now < at.saturating_add(AGAIN_SECS)) {
            continue;
        }
        sent.insert(id.clone(), now);
        out.push(body("ask", &format!("sec-{}", sent.alias_of(id)), &ask_text(n)));
    }
    let push = (!out.is_empty() && n > 0).then_some(n);
    (out, push)
}

/// The clear of finding `id`'s emit, once the owner handled it (正常, 是我加的, 30 天别报); none when it was never told.
pub(crate) fn plan_clear(sent: &Sent, id: &str) -> Option<Value> {
    sent.alias(id).map(|a| body("clear", &format!("sec-{a}"), ""))
}

/// What to say of `fails` failed cycles in a row: 「安全巡检停了」 once at `DOWN_AT`, cleared at 0 after that; else
/// nothing. The caller marks it (`down_told`) once it went.
pub(crate) fn plan_down(sent: &Sent, fails: u32) -> Option<Value> {
    let was = sent.contains_key(KEY_DOWN);
    match fails {
        0 if was => Some(body("clear", KEY_DOWN, "")),
        f if f >= DOWN_AT && !was => Some(body("ask", KEY_DOWN, DOWN_TEXT)),
        _ => None,
    }
}

fn down_told(sent: &mut Sent, said: &Value, now: u64) {
    if said["level"] == "clear" {
        sent.remove(KEY_DOWN);
    } else {
        sent.insert(KEY_DOWN.into(), now);
    }
}

/// The start and end (unix seconds) of the day before `now`'s, at `tz_min` minutes east of UTC.
pub fn yesterday(now: u64, tz_min: i32) -> (u64, u64) {
    let off = i64::from(tz_min) * 60;
    let local = now as i64 + off;
    let today = local - local.rem_euclid(DAY as i64) - off;
    let start = (today - DAY as i64).max(0) as u64;
    (start, today.max(0) as u64)
}

fn local_day(secs: u64, tz_min: i32) -> i64 {
    (secs as i64 + i64::from(tz_min) * 60).div_euclid(DAY as i64)
}

/// The morning line: yesterday's counts; when some 「正常」 run out within a week, a word to look at them (spec §4.3);
/// and what went wrong with the crew (spec §5.3): yesterday's wakes ran out, it did not answer twice in a row.
pub fn daily_text(book: &Book, allow: &Allow, crew: &Crew, now: u64, tz_min: i32) -> String {
    let (start, end) = yesterday(now, tz_min);
    let mut line = rapp_sec::book::daily_line(&book.counts_on(start, end));
    let n = allow.expiring(now).len();
    if n > 0 {
        line.push_str(&format!("。有 {n} 条你说过正常的快到期了，去安全巡检页看看"));
    }
    for bit in crew.daily_bits(&time::day(start.saturating_add_signed(i64::from(tz_min) * 60))) {
        line.push('。');
        line.push_str(bit);
    }
    line
}

/// The `sec-daily` emit, unless the Host's daily report carries the line (`host`) or it went today already.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_daily(sent: &Sent, book: &Book, allow: &Allow, crew: &Crew, now: u64, tz_min: i32, host: bool) -> Option<Value> {
    if host || sent.get(KEY_DAILY).is_some_and(|at| local_day(*at, tz_min) == local_day(now, tz_min)) {
        return None;
    }
    Some(body("info", KEY_DAILY, &daily_text(book, allow, crew, now, tz_min)))
}

/// When a 中 was told for the crew is kept apart from when it was told as a 高: a finding that gets to 高 later is told
/// then, whatever was said of it as a 中.
fn mid_key(id: &str) -> String {
    format!("mid:{id}")
}

/// 「安全巡检：有 N 件要你看（中）」.
pub fn mid_text(n: u32) -> String {
    format!("安全巡检：有 {n} 件要你看（中）")
}

fn open(f: &Finding) -> bool {
    !matches!(f.state.as_str(), "正常" | "已处理")
}

/// The emit and the count to push for a 中 the crew says to tell now (spec §5.3): as a 高 is told, the count only, at most
/// once in `AGAIN_SECS`; none for anything else (a 高 was told when it came). Marks it told.
pub(crate) fn plan_mid(sent: &mut Sent, f: &Finding, book: &Book, now: u64) -> Option<(Value, u32)> {
    if f.level != MEDIUM || !open(f) || f.quiet_until.as_deref().and_then(time::parse).is_some_and(|t| t > now) {
        return None;
    }
    let key = mid_key(&f.id);
    if sent.get(&key).is_some_and(|at| now < at.saturating_add(AGAIN_SECS)) {
        return None;
    }
    sent.insert(key, now);
    let told = book.findings.iter().filter(|x| x.level == MEDIUM && open(x) && sent.contains_key(&mid_key(&x.id))).count();
    let told = u32::try_from(told).unwrap_or(u32::MAX).max(1);
    let said = body("ask", &format!("sec-{}", sent.alias_of(&f.id)), &mid_text(told));
    Some((said, book.open().high.saturating_add(told)))
}

/// A 中 the crew says to tell now: its emit and a push, unless it was told within a day.
pub async fn push_mid(state: &Arc<State>, f: &Finding, book: &Book) {
    let dir = ledger::dir(&state.home);
    let now = time::now();
    let mut sent = load_sent(&dir);
    let Some((said, n)) = plan_mid(&mut sent, f, book, now) else { return };
    save_sent(&dir, &mut sent, now);
    emit(state, said);
    #[cfg(feature = "full")]
    crate::push::send_sec(state, n).await;
    #[cfg(not(feature = "full"))]
    let _ = n;
}

#[cfg(feature = "full")]
fn emit(state: &State, body: Value) -> bool {
    state.outbox.emit(body)
}

#[cfg(not(feature = "full"))]
fn emit(_: &State, _: Value) -> bool {
    false
}

/// The emits and the push for what a merge brought: each finding that is new or got to 高.
pub async fn after(state: &Arc<State>, m: &Merged, book: &Book) {
    let dir = ledger::dir(&state.home);
    let now = time::now();
    let mut sent = load_sent(&dir);
    let (emits, push) = plan_after(&mut sent, m, book, now);
    if emits.is_empty() {
        return;
    }
    save_sent(&dir, &mut sent, now);
    for e in emits {
        emit(state, e);
    }
    #[cfg(feature = "full")]
    if let Some(n) = push {
        crate::push::send_sec(state, n).await;
    }
    #[cfg(not(feature = "full"))]
    let _ = push;
}

/// Finding `id` was handled: its emit, if it was told, is cleared.
pub async fn clear(state: &Arc<State>, id: &str) {
    if let Some(said) = plan_clear(&load_sent(&ledger::dir(&state.home)), id) {
        emit(state, said);
    }
}

/// The engine failed `fails` cycles in a row: 「安全巡检停了」 once at 2, cleared when it works again.
pub async fn down(state: &Arc<State>, fails: u32) {
    let dir = ledger::dir(&state.home);
    let mut sent = load_sent(&dir);
    let Some(said) = plan_down(&sent, fails) else { return };
    // Not marked when there is no center service to tell: said once there is.
    if emit(state, said.clone()) {
        let now = time::now();
        down_told(&mut sent, &said, now);
        save_sent(&dir, &mut sent, now);
    }
}

/// Whether this device's Host sends a daily report (its round's `report.daily`): then it carries the line.
#[cfg(feature = "full")]
fn host_daily(state: &State) -> bool {
    let dir = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.dir.clone());
    dir.is_some_and(|d| rapp_patrol::config::Config::load(&d).is_ok_and(|c| c.report.daily))
}

#[cfg(not(feature = "full"))]
fn host_daily(_: &State) -> bool {
    false
}

/// The morning line of yesterday (by `tz_min`, this computer's offset from UTC in minutes): left to the Host's daily
/// report when this device has a Host that sends one, else emitted as `sec-daily`, once a day.
pub async fn daily(state: &Arc<State>, book: &Book, allow: &Allow, tz_min: i32) {
    let dir = ledger::dir(&state.home);
    let now = time::now();
    let mut sent = load_sent(&dir);
    let crew = crew_of(&dir);
    let Some(said) = plan_daily(&sent, book, allow, &crew, now, tz_min, host_daily(state)) else { return };
    if emit(state, said) {
        sent.insert(KEY_DAILY.into(), now);
        save_sent(&dir, &mut sent, now);
    }
}

/// This computer's offset from UTC now, in minutes.
pub fn tz_min() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

/// The line of the security check in `dir` (`local/sec`) for the Host's daily report, while this device is on and sums
/// up (`status.json`'s `on` and `me`).
pub(crate) fn host_line(dir: &Path, now: u64, tz_min: i32) -> Option<String> {
    let status: Value = serde_json::from_slice(&std::fs::read(dir.join(STATUS)).ok()?).ok()?;
    if status["on"] != true || status["me"] != true {
        return None;
    }
    let book = Book::parse(&std::fs::read_to_string(dir.join(FINDINGS)).unwrap_or_default());
    let allow: Allow = std::fs::read(dir.join(ALLOW)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    Some(daily_text(&book, &allow, &crew_of(dir), now, tz_min))
}

/// The crew's record in `dir` (`crew.json`), with the rounds whose time is up closed (a service started again did not
/// close them).
fn crew_of(dir: &Path) -> Crew {
    let mut c: Crew = std::fs::read(dir.join("crew.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    c.expire(time::now(), crew_wait());
    c
}

/// The seconds a round of the crew has: `RAPP_SEC_CREW_WAIT`, else ten minutes.
pub fn crew_wait() -> u64 {
    std::env::var("RAPP_SEC_CREW_WAIT").ok().and_then(|s| s.parse().ok()).filter(|n| *n > 0).unwrap_or(rapp_sec::crew::WAIT_SECS)
}

/// The line the Host's daily report carries: while this device is on and sums up, yesterday's counts.
pub fn daily_for_host(state: &State) -> Option<String> {
    host_line(&ledger::dir(&state.home), time::now(), tz_min())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_sec::allow::Item;
    use rapp_sec::finding::{finding_id, Evidence, Finding, From, Subject, LOW, MEDIUM};

    const D1: u64 = 1_798_588_800; // 2026-12-30T00:00:00Z
    const H: u64 = 3600;

    fn f(rule: &str, level: &str, at: u64) -> Finding {
        Finding {
            id: finding_id(rule, "112.97.x.x", &time::day(at)),
            rule: vec![rule.into()],
            level: level.into(),
            title: "一台没见过的设备连上了".into(),
            hint: None,
            subject: Subject { id: Some("512345678".into()), name: Some("MacBook-Air".into()), fp8: Some("90b4b70c".into()), fp: None, mine: false },
            from: Some(From { ip: "112.97.3.4".into(), ip2: "112.97.x.x".into() }),
            target: None,
            count: 1,
            first: time::format(at),
            last: time::format(at),
            effect: None,
            evidence: vec![Evidence { source: "本机".into(), date: time::day(at), n: 1 }],
            fix: None,
            actions: vec![],
            state: "新".into(),
            scope: None,
            note: None,
            segs: 1,
            quiet_until: None,
            scopes: Default::default(),
            by_hour: Default::default(),
        }
    }

    fn merged(book: &mut Book, found: Vec<Finding>, now: u64) -> Merged {
        book.merge(found, now)
    }

    #[test]
    fn emit_has_no_ip_name_or_id() {
        let mut book = Book::default();
        let one = f("L4", HIGH, D1 + H);
        let m = merged(&mut book, vec![one.clone(), f("L8", LOW, D1 + H)], D1 + H);
        let mut sent = Sent::new();
        let (emits, push) = plan_after(&mut sent, &m, &book, D1 + H);
        assert_eq!(emits.len(), 1, "only 高 is told");
        assert_eq!(push, Some(1));
        let e = &emits[0];
        assert_eq!((e["t"].as_str(), e["src"].as_str(), e["level"].as_str()), (Some("emit"), Some("sec"), Some("ask")));
        let key = e["key"].as_str().unwrap();
        assert!(!key.contains(&one.id), "the key is not the finding's id: {key}");
        let alias = key.strip_prefix("sec-").unwrap();
        assert!(alias.len() == 12 && alias.bytes().all(|b| b.is_ascii_hexdigit()), "{key}");
        // The same finding is told by the same key; another by another.
        let again = Merged { new: vec![], raised: vec![one.id.clone()] };
        assert_eq!(plan_after(&mut sent, &again, &book, D1 + 26 * H).0[0]["key"], key);
        let two = f("L5", HIGH, D1 + 2 * H);
        let m = merged(&mut book, vec![two], D1 + 2 * H);
        assert_ne!(plan_after(&mut sent, &m, &book, D1 + 2 * H).0[0]["key"], key);
        // Kept in sent.json.
        let t = tempfile::tempdir().unwrap();
        save_sent(t.path(), &mut sent, D1 + 3 * H);
        assert_eq!(load_sent(t.path()).alias(&one.id), Some(alias));
        let text = e["text"].as_str().unwrap();
        assert_eq!(text, "安全巡检：有 1 件要你看（高）");
        let ip = regex_lite_ip(text);
        assert!(!ip, "{text}");
        for no in ["MacBook-Air", "512345678", "90b4b70c", "112.97", one.id.as_str()] {
            assert!(!text.contains(no), "{text} has {no}");
        }
        // Nothing but these five keys.
        let mut keys: Vec<&str> = e.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["key", "level", "src", "t", "text"]);
    }

    /// Whether `s` has four dot-separated numbers in a row.
    fn regex_lite_ip(s: &str) -> bool {
        let w: Vec<&str> = s.split(|c: char| !(c.is_ascii_digit() || c == '.')).collect();
        w.iter().any(|t| t.split('.').filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).count() >= 4)
    }

    #[test]
    fn reminded_at_most_once_a_day() {
        let mut book = Book::default();
        let one = f("L4", HIGH, D1 + H);
        let m = merged(&mut book, vec![one.clone()], D1 + H);
        let mut sent = Sent::new();
        assert_eq!(plan_after(&mut sent, &m, &book, D1 + H).0.len(), 1);
        // Brought up again (got worse with another rule) within a day: not told again.
        let again = Merged { new: vec![], raised: vec![one.id.clone()] };
        let (emits, push) = plan_after(&mut sent, &again, &book, D1 + 10 * H);
        assert!(emits.is_empty() && push.is_none());
        // A day later it may be.
        assert_eq!(plan_after(&mut sent, &again, &book, D1 + 25 * H).0.len(), 1);
        // A second 高 counts in the next one's text.
        let two = f("L5", HIGH, D1 + 26 * H);
        let m = merged(&mut book, vec![two.clone()], D1 + 26 * H);
        let (emits, push) = plan_after(&mut sent, &m, &book, D1 + 26 * H);
        assert_eq!((emits.len(), push), (1, Some(2)));
        assert_eq!(emits[0]["text"], "安全巡检：有 2 件要你看（高）");
        // Handled: not told.
        book.set_state(&two.id, "已处理");
        assert!(plan_after(&mut sent, &Merged { new: vec![], raised: vec![two.id.clone()] }, &book, D1 + 60 * H).0.is_empty());
        // The same id twice in one merge is one emit.
        let mut sent = Sent::new();
        let twice = Merged { new: vec![one.id.clone()], raised: vec![one.id.clone()] };
        assert_eq!(plan_after(&mut sent, &twice, &book, D1 + 60 * H).0.len(), 1);
    }

    #[test]
    fn quiet_for_30_days_is_not_reminded() {
        let mut book = Book::default();
        let one = f("L4", HIGH, D1 + H);
        book.merge(vec![one.clone()], D1 + H);
        book.quiet(&one.id, D1 + H);
        let m = Merged { new: vec![], raised: vec![one.id.clone()] };
        let mut sent = Sent::new();
        assert!(plan_after(&mut sent, &m, &book, D1 + 2 * H).0.is_empty());
        assert!(plan_after(&mut sent, &m, &book, D1 + 29 * DAY).0.is_empty());
        assert_eq!(plan_after(&mut sent, &m, &book, D1 + H + 30 * DAY).0.len(), 1, "it ran out");
        // 中 is not told (phase 3 may).
        let mid = f("L7", MEDIUM, D1 + H);
        book.merge(vec![mid.clone()], D1 + H);
        assert!(plan_after(&mut Sent::new(), &Merged { new: vec![mid.id], raised: vec![] }, &book, D1 + 2 * H).0.is_empty());
    }

    #[test]
    fn a_handled_finding_is_cleared_by_its_key() {
        let mut book = Book::default();
        let one = f("L4", HIGH, D1 + H);
        let m = merged(&mut book, vec![one.clone()], D1 + H);
        let mut sent = Sent::new();
        assert_eq!(plan_clear(&sent, &one.id), None, "never told: nothing to clear");
        let key = plan_after(&mut sent, &m, &book, D1 + H).0[0]["key"].clone();
        assert_eq!(plan_clear(&sent, &one.id), Some(json!({"t": "emit", "src": "sec", "level": "clear", "key": key, "text": ""})));
    }

    #[test]
    fn a_mid_the_crew_says_to_tell_goes_as_a_high_does() {
        let mut book = Book::default();
        let mid = f("L7", MEDIUM, D1 + H);
        let high = f("L4", HIGH, D1 + H);
        let low = f("L8", LOW, D1 + H);
        book.merge(vec![mid.clone(), high.clone(), low.clone()], D1 + H);
        let mid = book.get(&mid.id).cloned().unwrap();
        let mut sent = Sent::new();
        let (said, n) = plan_mid(&mut sent, &mid, &book, D1 + 2 * H).unwrap();
        assert_eq!(said["text"], "安全巡检：有 1 件要你看（中）");
        assert_eq!((said["level"].as_str(), said["src"].as_str()), (Some("ask"), Some("sec")));
        assert!(!said["key"].as_str().unwrap().contains(&mid.id));
        assert_eq!(n, 2, "the lock screen counts the 高 too");
        for no in ["MacBook-Air", "512345678", "90b4b70c", "112.97"] {
            assert!(!said.to_string().contains(no), "{said} has {no}");
        }
        assert_eq!(plan_mid(&mut sent, &mid, &book, D1 + 3 * H), None, "once a day");
        // Got to 高 after: told as a 高 is, the 中's push does not hold it back.
        let raised = Merged { new: vec![], raised: vec![mid.id.clone()] };
        let mut up = book.clone();
        up.findings.iter_mut().find(|x| x.id == mid.id).unwrap().level = HIGH.into();
        let (emits, _) = plan_after(&mut sent, &raised, &up, D1 + 3 * H);
        assert_eq!(emits.len(), 1, "the 高 goes");
        assert_eq!(emits[0]["key"], said["key"], "by the same alias");
        assert!(plan_mid(&mut sent, &mid, &book, D1 + 27 * H).is_some());
        // A 高 was told when it came; a 低 is not told.
        let high = book.get(&high.id).cloned().unwrap();
        assert_eq!(plan_mid(&mut Sent::new(), &high, &book, D1 + 2 * H), None);
        assert_eq!(plan_mid(&mut Sent::new(), &low, &book, D1 + 2 * H), None);
        // Handled: not told.
        book.set_state(&mid.id, "正常");
        let handled = book.get(&mid.id).cloned().unwrap();
        assert_eq!(plan_mid(&mut Sent::new(), &handled, &book, D1 + 2 * H), None);
    }

    #[test]
    fn the_morning_line_says_what_went_wrong_with_the_crew() {
        let now = D1 + 9 * H;
        let mut crew = Crew::default();
        crew.on_duty("term:pty:0000000000000007", "安全巡检", D1);
        crew.spent_on = "2026-12-29".into();
        crew.missed = 2;
        let text = daily_text(&Book::default(), &Allow::default(), &crew, now, 0);
        assert_eq!(text, "安全巡检：昨天 0 件高、0 件中、0 件低。昨天小弟的额度用完了。安全巡检小弟没回");
        crew.spent_on = "2026-12-30".into();
        crew.missed = 1;
        assert_eq!(daily_text(&Book::default(), &Allow::default(), &crew, now, 0), "安全巡检：昨天 0 件高、0 件中、0 件低");
    }

    #[test]
    fn down_after_two_fails_and_cleared() {
        let mut sent = Sent::new();
        assert_eq!(plan_down(&sent, 0), None);
        assert_eq!(plan_down(&sent, 1), None);
        let said = plan_down(&sent, 2).unwrap();
        assert_eq!(said, json!({"t": "emit", "src": "sec", "level": "ask", "key": "sec-down", "text": "安全巡检停了"}));
        // Not gone out (no center service): said again at the next one.
        assert!(plan_down(&sent, 3).is_some());
        down_told(&mut sent, &said, D1);
        assert_eq!(plan_down(&sent, 3), None);
        assert_eq!(plan_down(&sent, 1), None);
        let clear = plan_down(&sent, 0).unwrap();
        assert_eq!(clear, json!({"t": "emit", "src": "sec", "level": "clear", "key": "sec-down", "text": ""}));
        down_told(&mut sent, &clear, D1 + H);
        assert_eq!(plan_down(&sent, 0), None);
        assert!(plan_down(&sent, 2).is_some(), "down again");
    }

    #[test]
    fn daily_without_host_emits_sec_daily() {
        // UTC+8: 2026-12-30 08:30 there is 00:30 UTC; its 「昨天」 is 12-29 there, 12-28T16:00Z to 12-29T16:00Z.
        let tz = 480;
        let now = D1 + 30 * 60;
        assert_eq!(yesterday(now, tz), (D1 - DAY - 8 * H, D1 - 8 * H));
        assert_eq!(yesterday(D1 + 12 * H, 0), (D1 - DAY, D1));
        let mut book = Book::default();
        book.merge(vec![f("L4", HIGH, D1 - 10 * H), f("L7", MEDIUM, D1 - 9 * H), f("L8", LOW, D1 - 7 * H)], now);
        // 12-29T17:00Z is 12-30 01:00 there: today, not yesterday.
        book.merge(vec![f("L6", LOW, D1 - 7 * H + 60)], now);
        let sent = Sent::new();
        let said = plan_daily(&sent, &book, &Allow::default(), &Crew::default(), now, tz, false).unwrap();
        assert_eq!(said, json!({"t": "emit", "src": "sec", "level": "info", "key": "sec-daily", "text": "安全巡检：昨天 1 件高、1 件中、0 件低"}));
        assert_eq!(plan_daily(&sent, &book, &Allow::default(), &Crew::default(), now, tz, true), None, "the Host's daily carries it");
        // Once a day there.
        let mut sent = Sent::new();
        sent.insert(KEY_DAILY.into(), now);
        assert_eq!(plan_daily(&sent, &book, &Allow::default(), &Crew::default(), now + 10 * H, tz, false), None);
        assert!(plan_daily(&sent, &book, &Allow::default(), &Crew::default(), now + 24 * H, tz, false).is_some());
    }

    #[test]
    fn daily_asks_about_expiring() {
        let now = D1 + 9 * H;
        let item = |until: u64| Item { rule: "L8".into(), fp8: "90b4b70c".into(), scope: Some("112.97.x.x".into()), why: "ok".into(), at: 1, until: Some(until) };
        let allow = Allow { items: vec![item(now + 3 * DAY), item(now + 6 * DAY), item(now + 30 * DAY)] };
        let text = daily_text(&Book::default(), &allow, &Crew::default(), now, 0);
        assert_eq!(text, "安全巡检：昨天 0 件高、0 件中、0 件低。有 2 条你说过正常的快到期了，去安全巡检页看看");
        assert_eq!(daily_text(&Book::default(), &Allow::default(), &Crew::default(), now, 0), "安全巡检：昨天 0 件高、0 件中、0 件低");
    }

    #[test]
    fn the_host_line_only_while_on_and_summing_up() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        let now = D1 + 9 * H;
        assert_eq!(host_line(dir, now, 0), None, "never turned on");
        std::fs::write(dir.join(STATUS), json!({"on": true, "me": false}).to_string()).unwrap();
        assert_eq!(host_line(dir, now, 0), None, "another one sums up");
        std::fs::write(dir.join(STATUS), json!({"on": true, "me": true}).to_string()).unwrap();
        let mut book = Book::default();
        book.merge(vec![f("L4", HIGH, D1 - 5 * H)], now);
        std::fs::write(dir.join(FINDINGS), book.text()).unwrap();
        assert_eq!(host_line(dir, now, 0).as_deref(), Some("安全巡检：昨天 1 件高、0 件中、0 件低"));
    }

    #[test]
    fn sent_is_kept_and_old_ones_go() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("sec");
        let mut sent = Sent::new();
        sent.insert("old".into(), 1);
        sent.insert("new".into(), D1);
        save_sent(&dir, &mut sent, D1 + H);
        assert_eq!(load_sent(&dir).at.keys().collect::<Vec<_>>(), ["new"]);
        // Old files (only times) still read.
        std::fs::write(dir.join(SENT), r#"{"abc": 5, "sec-down": 6}"#).unwrap();
        assert_eq!(load_sent(&dir).get("sec-down"), Some(&6));
        std::fs::write(dir.join(SENT), "junk").unwrap();
        assert_eq!(load_sent(&dir), Sent::default());
    }
}
