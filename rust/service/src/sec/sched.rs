//! The security check's time table and lease (spec 2026-12-28-rapp-security-patrol-design §5.1, §5.4): every
//! `TICK_SECS` the computer that holds the lease asks the relay; every `every_h` hours it asks the other computers too;
//! after `daily` (local time) it makes the morning line. Not `rapp host cron`: it must run without a Host.
//!
//! The lease is the center service's prefs document `sec`: `{"lease": {"device", "until"}, "counts": {high, medium,
//! low}}`, written with `base` (a 409 reads again, once). Without a center service, every computer that is on sums
//! up, and the page says which ones are (`both`).

use super::engine::{self, Run, Who};
use super::{ledger, notify};
use crate::state::State;
use rapp_net::line::err;
use rapp_net::msg::Op;
use rapp_sec::{time, Counts};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub const SCHEDULE: &str = "schedule.json";
/// The center service's prefs document of the lease.
pub const DOC: &str = "sec";
pub const TICK_SECS: u64 = 900;
/// How often a computer without a center service asks the others whether they check too.
pub const BOTH_EVERY: u64 = 6 * 3600;
pub const EVERY_H: u32 = 6;
pub const MAX_EVERY_H: u32 = 168;
pub const DAILY: &str = "08:30";
const WAIT: Duration = Duration::from_secs(10);

/// `schedule.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    #[serde(default)]
    pub on: bool,
    /// Hours between asking the other computers.
    #[serde(default = "every_h")]
    pub every_h: u32,
    /// `HH:MM`, local time.
    #[serde(default = "daily")]
    pub daily: String,
    /// When it was turned on (Unix seconds): the devices enrolled before are known (spec §4.5).
    #[serde(default)]
    pub since: u64,
}

fn every_h() -> u32 {
    EVERY_H
}

fn daily() -> String {
    DAILY.into()
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule { on: false, every_h: EVERY_H, daily: DAILY.into(), since: 0 }
    }
}

pub fn load(dir: &Path) -> Schedule {
    std::fs::read(dir.join(SCHEDULE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The time between rounds: `RAPP_SEC_TICK` seconds in tests.
pub fn tick_secs() -> u64 {
    std::env::var("RAPP_SEC_TICK").ok().and_then(|s| s.parse().ok()).filter(|&s| s > 0).unwrap_or(TICK_SECS)
}

/// A lease is held this long past a round: three rounds.
pub fn lease_secs() -> u64 {
    3 * tick_secs()
}

/// `HH:MM`: two digits each.
pub fn parse_daily(s: &str) -> Option<(u32, u32)> {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' || !b.iter().enumerate().all(|(i, c)| i == 2 || c.is_ascii_digit()) {
        return None;
    }
    let (h, m) = (s[..2].parse().ok()?, s[3..].parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// The local day (`YYYY-MM-DD`) when the morning line is due now: past `daily` today, and not made today yet.
pub fn daily_due(daily: &str, done_on: &str, now: u64, tz_min: i32) -> Option<String> {
    let (h, m) = parse_daily(daily)?;
    let local = (now as i64 + i64::from(tz_min) * 60).max(0) as u64;
    let today = time::day(local);
    (local % 86_400 >= u64::from(h * 3600 + m * 60) && done_on != today).then_some(today)
}

/// Who holds the lease, until when.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub device: String,
    pub until: u64,
}

pub fn holder_of(data: &Value) -> Option<Holder> {
    serde_json::from_value(data.get("lease")?.clone()).ok().filter(|h: &Holder| !h.device.is_empty())
}

/// `data` with the lease `me`'s until `until`, and the open counts; what else it has is kept.
pub fn with_lease(data: Value, me: &str, until: u64, counts: Counts) -> Value {
    let mut d = if data.is_object() { data } else { json!({}) };
    d["lease"] = json!({"device": me, "until": until});
    d["counts"] = json!(counts);
    d
}

/// The prefs document of the lease, read and written with `base`.
pub(crate) trait Prefs {
    async fn get(&mut self) -> Result<(u64, Value), &'static str>;
    /// False: a 409, someone wrote it meanwhile.
    async fn put(&mut self, base: u64, at: u64, data: &Value) -> Result<bool, &'static str>;
}

/// The lease for `me` from `now` on: Ok(Ok) holding it, Ok(Err) another holds it (and `take` was not said). A 409 reads
/// again once; a second is `stale`.
pub(crate) async fn hold<P: Prefs>(p: &mut P, me: &str, now: u64, take: bool, counts: Counts) -> Result<Result<(), Holder>, &'static str> {
    for _ in 0..2 {
        let (base, data) = p.get().await?;
        if let Some(h) = holder_of(&data).filter(|h| h.device != me && h.until > now && !take) {
            return Ok(Err(h));
        }
        let next = with_lease(data, me, now.saturating_add(lease_secs()), counts);
        if p.put(base, now.saturating_mul(1000).max(base.saturating_add(1)), &next).await? {
            return Ok(Ok(()));
        }
    }
    Err("stale")
}

/// Lets go of the lease when `me` holds it.
pub(crate) async fn free<P: Prefs>(p: &mut P, me: &str, now: u64) -> Result<(), &'static str> {
    for _ in 0..2 {
        let (base, mut data) = p.get().await?;
        if holder_of(&data).is_none_or(|h| h.device != me) {
            return Ok(());
        }
        data["lease"]["until"] = json!(now);
        if p.put(base, now.saturating_mul(1000).max(base.saturating_add(1)), &data).await? {
            return Ok(());
        }
    }
    Err("stale")
}

/// The center service's prefs document `sec`.
struct Center(crate::outbox::send::Conn);

impl Prefs for Center {
    async fn get(&mut self) -> Result<(u64, Value), &'static str> {
        crate::center_doc::get_with(&mut self.0, DOC).await
    }

    async fn put(&mut self, base: u64, at: u64, data: &Value) -> Result<bool, &'static str> {
        let body = json!({"at": at, "base": base, "data": data});
        match tokio::time::timeout(WAIT, self.0.put_json(&format!("/prefs/v1/{DOC}"), &body)).await.map_err(|_| "timeout")?? {
            200..=299 => Ok(true),
            409 => Ok(false),
            404 => Err("too_old"),
            _ => Err("status"),
        }
    }
}

/// The lease on the chosen center service; `no_center` without one.
pub async fn lease(state: &Arc<State>, take: bool, counts: Counts) -> Result<Result<(), Holder>, &'static str> {
    let mut c = Center(crate::center_doc::conn(state).await?);
    hold(&mut c, &engine::me(state).device, time::now(), take, counts).await
}

/// What a round makes of asking for the lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Turn {
    /// This computer holds it now.
    Mine,
    /// Another holds it: this one does not sum up.
    Other(Holder),
    /// Written by another meanwhile twice: not this round.
    Skip,
    /// No center service: whoever is on sums up.
    Alone,
    /// The center service did not answer, and the lease as last read is not another's: go on.
    Kept,
}

impl Turn {
    /// Whether this computer sums up this round.
    pub(crate) fn me(&self) -> bool {
        matches!(self, Turn::Mine | Turn::Alone | Turn::Kept)
    }
}

/// The round's turn of what asking for the lease gave: only `no_center` is whoever-is-on; when the center service
/// blinks (or it was written meanwhile twice), the lease `cached` as last read still holds until it runs out, so two
/// computers do not both sum up.
pub(crate) fn turn_of(got: Result<Result<(), Holder>, &str>, cached: Option<&Holder>, me: &str, now: u64) -> Turn {
    match got {
        Ok(Ok(())) => Turn::Mine,
        Ok(Err(h)) => Turn::Other(h),
        Err("no_center") => Turn::Alone,
        Err(e) => match cached.filter(|h| h.until > now && h.device != me) {
            Some(h) => Turn::Other(h.clone()),
            None if e == "stale" => Turn::Skip,
            None => Turn::Kept,
        },
    }
}

/// Whether the morning line of `day` went already (the prefs document's `daily`, written by whoever sent it): a
/// computer that took the lease over does not send it twice.
pub(crate) async fn daily_gone<P: Prefs>(p: &mut P, day: &str) -> Result<bool, &'static str> {
    Ok(p.get().await?.1["daily"] == day)
}

/// Writes that the morning line of `day` went (the prefs document's `daily`); what else it has is kept.
pub(crate) async fn daily_mark<P: Prefs>(p: &mut P, day: &str, now: u64) -> Result<(), &'static str> {
    for _ in 0..2 {
        let (base, data) = p.get().await?;
        let mut d = if data.is_object() { data } else { json!({}) };
        d["daily"] = json!(day);
        if p.put(base, now.saturating_mul(1000).max(base.saturating_add(1)), &d).await? {
            return Ok(());
        }
    }
    Err("stale")
}

/// Runs `f` as a task of its own: false when it panicked. A round that panics does not end the time table.
async fn guarded<F: std::future::Future<Output = ()> + Send + 'static>(f: F) -> bool {
    match tokio::spawn(f).await {
        Ok(()) => true,
        Err(e) => !e.is_panic(),
    }
}

/// A round panicked: logged, and counted as a failed one (so 「安全巡检停了」 is said at the second).
async fn panicked(state: &Arc<State>) {
    state.log.event(rapp_net::log::Lvl::Warn, "sec_tick_panic", json!({}));
    let mut saved = engine::load_saved(&ledger::dir(&state.home));
    saved.fails = saved.fails.saturating_add(1);
    let fails = saved.fails;
    engine::write_status(state, saved).await;
    notify::down(state, fails).await;
}

/// `both`: this computer and the others that check too; empty when no other does.
pub fn both_of(me: &str, others: Vec<String>) -> Vec<String> {
    if others.is_empty() {
        return Vec::new();
    }
    std::iter::once(me.to_string()).chain(others).collect()
}

/// Without a center service: which other computers are on (their `sec_ls` status), every `BOTH_EVERY`.
async fn both(state: &Arc<State>, saved: &mut engine::Saved, now: u64) {
    if saved.both_at > 0 && now.saturating_sub(saved.both_at) < BOTH_EVERY {
        return;
    }
    let mine = engine::me(state);
    let mut asks = tokio::task::JoinSet::new();
    for h in crate::pipe::known_hosts(&state.home).into_iter().filter(|h| h.id != mine.device) {
        let state = state.clone();
        asks.spawn(async move {
            let r = tokio::time::timeout(engine::PEER_WAIT, crate::pipe::request(&state, &h.id, &Op::SecLs { days: Some(1) })).await;
            matches!(r, Ok(Ok(v)) if v["status"]["on"] == true).then_some(h.name)
        });
    }
    let mut others = Vec::new();
    while let Some(r) = asks.join_next().await {
        if let Ok(Some(name)) = r {
            others.push(name);
        }
    }
    others.sort();
    saved.both = both_of(&mine.name, others);
    saved.both_at = now;
}

/// The open findings' counts of the book in `dir`, read off the runtime's workers.
async fn open_counts(dir: &Path) -> Counts {
    let d = dir.to_path_buf();
    engine::blocking(move || engine::load_book(&d).open()).await
}

/// One round: the lease, then the run, then the morning line when it is due.
pub async fn tick(state: &Arc<State>) {
    let dir = ledger::dir(&state.home);
    let sched = load(&dir);
    if !sched.on {
        return;
    }
    let now = time::now();
    let counts = open_counts(&dir).await;
    let mut saved = engine::load_saved(&dir);
    let mine = engine::me(state).device;
    let turn = turn_of(lease(state, false, counts).await, saved.holder.as_ref(), &mine, now);
    match &turn {
        Turn::Mine => {
            saved.holder = Some(Holder { device: mine, until: now + lease_secs() });
            saved.both.clear();
        }
        Turn::Other(h) => {
            saved.holder = Some(h.clone());
            saved.both.clear();
        }
        Turn::Alone => both(state, &mut saved, now).await,
        Turn::Skip | Turn::Kept => {}
    }
    let me = turn.me();
    saved.me = me;
    engine::write_status(state, saved).await;
    if let Turn::Other(_) = turn {
        // Another sums up: what this one said of itself is not so any more.
        notify::down(state, 0).await;
    }
    if !me {
        return;
    }
    let collected = engine::load_saved(&dir).collected;
    let why = if now.saturating_sub(collected) >= u64::from(sched.every_h.max(1)) * 3600 { Run::Collect } else { Run::Tick };
    let _ = engine::run(state, why).await;
    let tz = notify::tz_min();
    let mut saved = engine::load_saved(&dir);
    if let Some(today) = daily_due(&sched.daily, &saved.daily_on, time::now(), tz) {
        // Sent already by the one that held the lease before: not again.
        let gone = match crate::center_doc::conn(state).await {
            Ok(c) => daily_gone(&mut Center(c), &today).await.unwrap_or(false),
            Err(_) => false,
        };
        if !gone {
            let d = dir.clone();
            let (book, allow) = engine::blocking(move || (engine::load_book(&d), engine::load_allow(&d))).await;
            notify::daily(state, &book, &allow, tz).await;
            if let Ok(c) = crate::center_doc::conn(state).await {
                let _ = daily_mark(&mut Center(c), &today, time::now()).await;
            }
        }
        saved.daily_on = today;
        saved.last.insert("daily".into(), time::format(time::now()));
        engine::write_status(state, saved).await;
    }
}

/// The time table: a round every `tick_secs`, the first a minute after the start.
pub fn spawn(state: Arc<State>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(tick_secs().min(60))).await;
        loop {
            let s = state.clone();
            if !guarded(async move { tick(&s).await }).await {
                panicked(&state).await;
            }
            tokio::time::sleep(Duration::from_secs(tick_secs())).await;
        }
    })
}

fn u32_of(cmd: &Value, key: &str, max: u32) -> Result<Option<u32>, Value> {
    match cmd.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| (1..=max).contains(n)).map(Some).ok_or_else(|| err(&format!("{key}: 1 to {max}"))),
    }
}

/// IPC `sec_on {every_h?, daily?, take?}`: this computer sums up from now. Another holding the lease without `take`:
/// `{ok:false, error:"held", summarizer}`.
pub async fn on(state: &Arc<State>, cmd: &Value) -> Value {
    let every = match u32_of(cmd, "every_h", MAX_EVERY_H) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let daily = match cmd.get("daily") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_str().filter(|s| parse_daily(s).is_some()) {
            Some(s) => Some(s.to_string()),
            None => return err("daily: HH:MM"),
        },
    };
    let take = cmd["take"] == true;
    let dir = ledger::dir(&state.home);
    let mut sched = load(&dir);
    let was = sched.on;
    let now = time::now();
    let mut saved = engine::load_saved(&dir);
    let mine = engine::me(state).device;
    match turn_of(lease(state, take, open_counts(&dir).await).await, saved.holder.as_ref(), &mine, now) {
        Turn::Mine => saved.holder = Some(Holder { device: mine, until: now + lease_secs() }),
        Turn::Other(h) if !take => {
            let name = engine::name_of(state)(&h.device);
            return json!({"ok": false, "error": "held", "summarizer": Who { device: h.device, name }});
        }
        // No center service, or it does not answer: this one sums up, until the next round says otherwise.
        _ => {}
    }
    saved.me = true;
    sched.on = true;
    if let Some(h) = every {
        sched.every_h = h;
    }
    if let Some(d) = daily {
        sched.daily = d;
    }
    if !was {
        sched.since = now;
    }
    if let Err(e) = engine::write_json(&dir, SCHEDULE, &sched) {
        return err(&e);
    }
    engine::write_status(state, saved).await;
    if !was {
        tokio::spawn(engine::prelearn_now(state.clone()));
    }
    rapp_net::line::ok(engine::status(state).await)
}

/// IPC `sec_off`: 定时巡检 off here; the lease is let go.
pub async fn off(state: &Arc<State>) -> Value {
    let dir = ledger::dir(&state.home);
    let mut sched = load(&dir);
    sched.on = false;
    if let Err(e) = engine::write_json(&dir, SCHEDULE, &sched) {
        return err(&e);
    }
    let mut saved = engine::load_saved(&dir);
    let mine = engine::me(state).device;
    if saved.me || saved.holder.as_ref().is_some_and(|h| h.device == mine) {
        if let Ok(c) = crate::center_doc::conn(state).await {
            let _ = free(&mut Center(c), &mine, time::now()).await;
        }
        saved.holder = None;
    }
    saved.me = false;
    let status = engine::write_status(state, saved).await;
    // Off here: 「安全巡检停了」 is not this one's to say any more.
    notify::down(state, 0).await;
    rapp_net::line::ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A center service's document, in memory: `conflicts` 409s first.
    #[derive(Default)]
    struct Fake {
        at: u64,
        data: Value,
        conflicts: u32,
        puts: u32,
    }

    impl Prefs for Fake {
        async fn get(&mut self) -> Result<(u64, Value), &'static str> {
            Ok((self.at, self.data.clone()))
        }

        async fn put(&mut self, base: u64, at: u64, data: &Value) -> Result<bool, &'static str> {
            self.puts += 1;
            if self.conflicts > 0 {
                self.conflicts -= 1;
                self.at += 1;
                return Ok(false);
            }
            assert_eq!(base, self.at, "written with the base it read");
            assert!(at > base);
            self.at = at;
            self.data = data.clone();
            Ok(true)
        }
    }

    const T0: u64 = 1_798_592_400;
    const C: Counts = Counts { high: 1, medium: 0, low: 2 };

    #[tokio::test]
    async fn lease_is_taken_renewed_and_left_to_the_holder() {
        let mut p = Fake { data: json!({"other": 1}), ..Fake::default() };
        assert_eq!(hold(&mut p, "A", T0, false, C).await, Ok(Ok(())));
        assert_eq!(holder_of(&p.data), Some(Holder { device: "A".into(), until: T0 + lease_secs() }));
        assert_eq!(p.data["counts"], json!({"high": 1, "medium": 0, "low": 2}));
        assert_eq!(p.data["other"], 1, "what else it has is kept");
        // Renewed by the holder.
        let t = T0 + tick_secs();
        assert_eq!(hold(&mut p, "A", t, false, C).await, Ok(Ok(())));
        assert_eq!(holder_of(&p.data).unwrap().until, t + lease_secs());
        // Another is told who holds it; nothing is written.
        let puts = p.puts;
        assert_eq!(hold(&mut p, "B", t + 1, false, C).await, Ok(Err(Holder { device: "A".into(), until: t + lease_secs() })));
        assert_eq!(p.puts, puts);
        // Unless it takes it (sec_on take).
        assert_eq!(hold(&mut p, "B", t + 2, true, C).await, Ok(Ok(())));
        assert_eq!(holder_of(&p.data).unwrap().device, "B");
        // Let go: another takes it at once.
        assert_eq!(free(&mut p, "B", t + 3).await, Ok(()));
        assert_eq!(hold(&mut p, "A", t + 4, false, C).await, Ok(Ok(())));
        // Letting go of another's lease does nothing.
        assert_eq!(free(&mut p, "B", t + 5).await, Ok(()));
        assert_eq!(holder_of(&p.data).unwrap().device, "A");
    }

    #[tokio::test]
    async fn lease_conflict_retries() {
        let mut p = Fake { conflicts: 1, ..Fake::default() };
        assert_eq!(hold(&mut p, "A", T0, false, C).await, Ok(Ok(())), "a 409 reads again once");
        assert_eq!(p.puts, 2);
        let mut p = Fake { conflicts: 2, ..Fake::default() };
        assert_eq!(hold(&mut p, "A", T0, false, C).await, Err("stale"), "a second is not this round");
        assert_eq!(holder_of(&p.data), None);
    }

    #[tokio::test]
    async fn expired_lease_is_taken_after_three_ticks() {
        let tick = tick_secs();
        let mut p = Fake::default();
        assert_eq!(hold(&mut p, "A", T0, false, C).await, Ok(Ok(())));
        // A stops; B is told no for three rounds, then takes it.
        for i in 1..3 {
            assert!(matches!(hold(&mut p, "B", T0 + i * tick, false, C).await, Ok(Err(_))), "round {i}");
        }
        assert_eq!(hold(&mut p, "B", T0 + 3 * tick, false, C).await, Ok(Ok(())));
        assert_eq!(holder_of(&p.data).unwrap().device, "B");
    }

    #[test]
    fn no_center_both_on_is_said() {
        assert_eq!(both_of("Brece M4", vec!["PodcastMan".into()]), ["Brece M4", "PodcastMan"]);
        assert!(both_of("Brece M4", vec![]).is_empty());
        // The status has it only without a center service, while on.
        let me = Who { device: "1".into(), name: "Brece M4".into() };
        let mut s = engine::Saved { me: true, both: both_of("Brece M4", vec!["PodcastMan".into()]), ..Default::default() };
        let names = |id: &str| id.to_string();
        let book = rapp_sec::Book::default();
        let base = rapp_sec::Baseline::default();
        s.refresh(true, &me, false, &book, &base, T0, 0, &names);
        let v = s.status();
        assert_eq!(v["both"], json!(["Brece M4", "PodcastMan"]));
        assert_eq!(v["summarizer"], json!({"device": "1", "name": "Brece M4"}));
        assert_eq!(v["me"], true);
        s.refresh(true, &me, true, &book, &base, T0, 0, &names);
        assert!(s.status().get("both").is_none(), "with a center service the lease says who");
    }

    #[test]
    fn daily_is_due_once_a_day_after_its_time() {
        assert_eq!(parse_daily("08:30"), Some((8, 30)));
        for bad in ["8:30", "24:00", "08:60", "0830", "08-30", "aa:bb"] {
            assert_eq!(parse_daily(bad), None, "{bad}");
        }
        // T0 is 01:00 UTC, 09:00 at UTC+8.
        assert_eq!(daily_due("08:30", "", T0, 480).as_deref(), Some("2026-12-30"));
        assert_eq!(daily_due("08:30", "2026-12-30", T0, 480), None, "made today already");
        assert_eq!(daily_due("09:30", "", T0, 480), None, "not yet");
        assert_eq!(daily_due("08:30", "", T0, 0), None, "01:00 at UTC");
    }

    #[test]
    fn only_no_center_is_whoever_is_on() {
        let other = Holder { device: "B".into(), until: T0 + 100 };
        let mine = Holder { device: "A".into(), until: T0 + 100 };
        assert_eq!(turn_of(Ok(Ok(())), None, "A", T0), Turn::Mine);
        assert_eq!(turn_of(Ok(Err(other.clone())), None, "A", T0), Turn::Other(other.clone()));
        assert_eq!(turn_of(Err("no_center"), Some(&other), "A", T0), Turn::Alone);
        // The center blinked: the lease as last read still holds.
        for e in ["timeout", "dial", "status", "too_old", "stale"] {
            assert_eq!(turn_of(Err(e), Some(&other), "A", T0), Turn::Other(other.clone()), "{e}");
        }
        assert_eq!(turn_of(Err("timeout"), Some(&mine), "A", T0), Turn::Kept);
        assert_eq!(turn_of(Err("timeout"), Some(&other), "A", T0 + 100), Turn::Kept, "it ran out");
        assert_eq!(turn_of(Err("timeout"), None, "A", T0), Turn::Kept);
        assert_eq!(turn_of(Err("stale"), Some(&mine), "A", T0), Turn::Skip, "written by another meanwhile twice");
        assert_eq!(turn_of(Err("stale"), None, "A", T0), Turn::Skip);
        assert!(Turn::Mine.me() && Turn::Kept.me() && Turn::Alone.me());
        assert!(!Turn::Other(other).me() && !Turn::Skip.me());
    }

    #[tokio::test]
    async fn the_daily_goes_once_across_computers() {
        let mut p = Fake::default();
        assert_eq!(hold(&mut p, "A", T0, false, C).await, Ok(Ok(())));
        assert_eq!(daily_gone(&mut p, "2026-12-30").await, Ok(false));
        assert_eq!(daily_mark(&mut p, "2026-12-30", T0 + 1).await, Ok(()));
        assert_eq!(daily_gone(&mut p, "2026-12-30").await, Ok(true), "the one that takes over sees it went");
        assert_eq!(holder_of(&p.data).unwrap().device, "A", "the lease is kept");
        assert_eq!(hold(&mut p, "A", T0 + 2, false, C).await, Ok(Ok(())));
        assert_eq!(p.data["daily"], "2026-12-30", "the lease keeps the stamp");
        assert_eq!(daily_gone(&mut p, "2026-12-31").await, Ok(false));
        let mut p = Fake { conflicts: 1, ..Fake::default() };
        assert_eq!(daily_mark(&mut p, "2026-12-30", T0).await, Ok(()), "a 409 reads again once");
    }

    #[tokio::test]
    async fn a_panicking_round_is_caught_and_lets_go_of_busy() {
        assert!(!guarded(async {
            let _busy = engine::Busy::take().expect("not busy");
            panic!("boom");
        })
        .await);
        assert!(engine::Busy::take().is_some(), "busy let go after the panic");
        assert!(guarded(async {}).await);
    }

    #[test]
    fn schedule_defaults() {
        let s: Schedule = serde_json::from_value(json!({"on": true})).unwrap();
        assert_eq!(s, Schedule { on: true, every_h: 6, daily: "08:30".into(), since: 0 });
        assert_eq!(TICK_SECS, 900);
    }
}
