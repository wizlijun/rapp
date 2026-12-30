//! The security check's engine (spec 2026-12-28-rapp-security-patrol-design §5.1, plan 2026-12-30 Task 9): one run
//! asks the relay for the family's digest, reads this computer's own ledger and, now and then, every other computer's
//! (`sec_findings`), runs the relay's rules and the family's, leaves out what the owner said is usual, merges what is
//! found into the book (`findings.jsonl`) and learns the baseline; then `notify` tells what is new.
//!
//! Everything is kept in `ledger::dir` (`<RAPP_HOME>/local/sec/`) of the computer that sums up: `findings.jsonl`,
//! `baseline.json`, `allow.json` and `status.json` (the `sec_status` answer, with the engine's own fields beside it).
//! Only one run at a time (`busy`).

use super::sched::{self, Holder, Schedule};
use super::{fetch, known, ledger, notify, report_of, Got};
use crate::state::State;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use rapp_sec::allow::OK_DAYS;
use rapp_sec::baseline::{tier_named, Seen};
use rapp_sec::finding::{self, HIGH, LOW, MEDIUM};
use rapp_sec::{family, scan, time, Allow, Baseline, Book, Counts, Digest, Finding, Known, Local, Merged, Quiet, Report};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

pub const BASELINE: &str = "baseline.json";
/// Each computer is given this long to answer `sec_findings` in a run.
pub const PEER_WAIT: Duration = Duration::from_secs(20);
/// And this long for the 30 days of turning on.
pub const PRELEARN_WAIT: Duration = Duration::from_secs(60);
const DAY: u64 = 86_400;
/// The window of each run: the relay's last day, this computer's last day. Runs overlap; the book merges them.
pub const DIGEST_MIN: u32 = 1440;
pub const LOCAL_SECS: u64 = DAY;
/// What turning on learns from: the relay keeps 48 hours, the ledgers 30 days.
pub const PRELEARN_DIGEST_MIN: u32 = rapp_sec::digest::MAX_SINCE_MIN;
pub const PRELEARN_MIN: u32 = super::ops::MAX_SINCE_MIN;
/// `sec_ls`'s days: 7 by default, at most 90.
pub const LS_DAYS: u32 = 7;
pub const LS_MAX_DAYS: u32 = 90;
/// The most of `sec_ls`'s findings, in bytes of JSON: what a reply line may hold (the readers stop at 1 MB), with room.
pub const LS_MAX: usize = 900 * 1024;
/// Room in `sec_ls` for the status beside the findings and the allow list.
const LS_STATUS_ROOM: usize = 32 * 1024;
/// What another computer's `sec_findings` may say: a title, fix or hint of this many characters, a name of
/// `rapp_sec::event::NAME_MAX`; counts of the last 30 days (and an hour ahead, for clocks a little off).
pub const TEXT_MAX: usize = 200;
const PEER_BACK: u64 = 30 * DAY;
const PEER_AHEAD: u64 = 3600;
pub const NO_SUCH: &str = "no such finding";
pub const BUSY: &str = "busy";
/// Where a digest's findings came from.
pub const RELAY_SOURCE: &str = "中继摘要";

/// What starts a run: the 15-minute round (the relay and this computer), the round that also asks the other
/// computers (every `every_h` hours), and 现在查一次 (all of it, now).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Tick,
    Collect,
    Now,
}

static RUNNING: AtomicBool = AtomicBool::new(false);
/// Held while the files are read, changed and written: a button and a run do not undo each other.
static FILES: Mutex<()> = Mutex::new(());

/// The one run going on: let go when dropped (a run that panics too).
pub(crate) struct Busy;

impl Busy {
    pub(crate) fn take() -> Option<Busy> {
        RUNNING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Busy)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn files() -> MutexGuard<'static, ()> {
    FILES.lock().unwrap_or_else(|e| e.into_inner())
}

/// A device as `summarizer` names it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub device: String,
    pub name: String,
}

/// `status.json`: the `sec_status` answer (plan 「数据约定」), and what the engine keeps for its next round.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Saved {
    #[serde(default)]
    pub on: bool,
    /// This computer sums up.
    #[serde(default)]
    pub me: bool,
    #[serde(default)]
    pub summarizer: Option<Who>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub both: Vec<String>,
    /// RFC 3339 of each part's last run: `digest`, `collect`, `daily`.
    #[serde(default)]
    pub last: BTreeMap<String, String>,
    #[serde(default)]
    pub fails: u32,
    #[serde(default)]
    pub coverage: Vec<String>,
    #[serde(default)]
    pub yesterday: Counts,
    #[serde(default)]
    pub open: Counts,
    #[serde(default)]
    pub learning: bool,
    /// The lease as last read.
    #[serde(default)]
    pub holder: Option<Holder>,
    /// When the other computers were last asked (Unix seconds).
    #[serde(default)]
    pub collected: u64,
    /// The local day the morning line was last made (`YYYY-MM-DD`).
    #[serde(default)]
    pub daily_on: String,
    /// When the others were last asked whether they check too (no center service).
    #[serde(default)]
    pub both_at: u64,
}

impl Saved {
    /// What `sec_status` answers: the 「数据约定」 fields only.
    pub fn status(&self) -> Value {
        let mut v = json!({
            "on": self.on,
            "me": self.me,
            "summarizer": self.summarizer,
            "last": self.last,
            "fails": self.fails,
            "coverage": self.coverage,
            "yesterday": self.yesterday,
            "open": self.open,
            "learning": self.learning,
        });
        if !self.both.is_empty() {
            v["both"] = json!(self.both);
        }
        v
    }

    /// The status of now: who sums up, yesterday's and the open counts, whether it still learns.
    #[allow(clippy::too_many_arguments)]
    pub fn refresh(&mut self, on: bool, me: &Who, center: bool, book: &Book, base: &Baseline, now: u64, tz_min: i32, name_of: &dyn Fn(&str) -> String) {
        self.on = on;
        self.me = on && self.me;
        self.summarizer = if self.me {
            Some(me.clone())
        } else {
            self.holder.as_ref().filter(|h| h.until > now && h.device != me.device).map(|h| Who { device: h.device.clone(), name: name_of(&h.device) })
        };
        if center || !on {
            self.both.clear();
        }
        let (start, end) = notify::yesterday(now, tz_min);
        self.yesterday = book.counts_on(start, end);
        self.open = book.open();
        self.learning = on && !base.ready(now);
    }
}

fn read_json<T: DeserializeOwned + Default>(dir: &Path, name: &str) -> T {
    std::fs::read(dir.join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub(crate) fn write_json<T: Serialize>(dir: &Path, name: &str, v: &T) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    rapp_net::config::write_private(&dir.join(name), &data).map_err(|e| format!("{e:#}"))
}

pub fn load_book(dir: &Path) -> Book {
    Book::parse(&std::fs::read_to_string(dir.join(notify::FINDINGS)).unwrap_or_default())
}

pub(crate) fn save_book(dir: &Path, book: &Book) -> Result<(), String> {
    rapp_net::config::write_private(&dir.join(notify::FINDINGS), book.text().as_bytes()).map_err(|e| format!("{e:#}"))
}

pub fn load_allow(dir: &Path) -> Allow {
    read_json(dir, notify::ALLOW)
}

pub fn load_baseline(dir: &Path) -> Baseline {
    read_json(dir, BASELINE)
}

pub fn load_saved(dir: &Path) -> Saved {
    read_json(dir, notify::STATUS)
}

/// This computer's ID and name.
pub fn me(state: &State) -> Who {
    let cfg = state.cfg.lock().unwrap_or_else(|e| e.into_inner());
    Who { device: cfg.id.clone().unwrap_or_default(), name: cfg.name.clone() }
}

/// A device's name, as this computer knows it; else its ID.
pub fn name_of(state: &State) -> impl Fn(&str) -> String {
    let mut names = known(state).names;
    let m = me(state);
    names.insert(m.device, m.name);
    move |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_string())
}

/// `f` on a thread for blocking work (the files), not on a worker of the runtime; a panic in it goes on in the caller.
pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(f).await {
        Ok(v) => v,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

/// Writes `saved` as it is now (`status.json`), and answers its status.
pub async fn write_status(state: &Arc<State>, mut saved: Saved) -> Value {
    let dir = ledger::dir(&state.home);
    let center = crate::center_doc::has_center(state);
    let (mine, names) = (me(state), name_of(state));
    let mut v = blocking(move || {
        let now = time::now();
        let on = sched::load(&dir).on;
        let _g = files();
        saved.refresh(on, &mine, center, &load_book(&dir), &load_baseline(&dir), now, notify::tz_min(), &names);
        let _ = write_json(&dir, notify::STATUS, &saved);
        saved.status()
    })
    .await;
    super::crew::status_into(state, &mut v);
    // The relay's list of revoked fingerprints, as last pushed (P4 plan design 3), for the device list's 「已吊销」.
    v["revoked"] = json!(super::revoke::load_revoked(&state.home));
    v
}

/// Whether this computer sums up now.
pub fn summing(state: &State) -> bool {
    let dir = ledger::dir(&state.home);
    sched::load(&dir).on && load_saved(&dir).me
}

/// What the evidence of a run is: the relay's digest, if it gave one, and every computer's ledger.
#[derive(Default, Debug, Clone)]
pub struct Evidence {
    pub digest: Option<Digest>,
    pub locals: Vec<Local>,
}

/// The digest of what asking the relay gave, and the coverage when there is none; true when the relay failed.
pub fn split(got: Got) -> (Option<Digest>, Vec<String>, bool) {
    match got {
        Got::Digest(d) => (Some(d), Vec::new(), false),
        Got::Failed(e) => (None, report_of(Got::Failed(e), &Known::default()).coverage, true),
        other => (None, report_of(other, &Known::default()).coverage, false),
    }
}

/// A computer's answer to `sec_findings`: its `Local`, or the line of coverage that says why there is none.
pub fn answer_of(name: &str, r: Result<Value, String>) -> Result<Local, String> {
    let v = r.map_err(|_| format!("{name} 没查到（连不上）"))?;
    if v["ok"] != true {
        return Err(match v["error"].as_str().unwrap_or("") {
            "unknown op" | "bad request" | "old version" => format!("{name} 还没升级"),
            "" => format!("{name} 没查到"),
            e => format!("{name} 没查到（{e}）"),
        });
    }
    let mut l: Local = serde_json::from_value(v["local"].clone()).map_err(|_| format!("{name} 没查到（回答看不懂）"))?;
    l.coverage = l.coverage.iter().map(|c| format!("{name}：{c}")).collect();
    Ok(l)
}

fn fp8(fp: &str) -> String {
    fp.chars().take(8).collect()
}

fn cut(s: &mut String, max: usize) {
    if s.chars().count() > max {
        *s = s.chars().take(max).collect();
    }
}

fn cut_opt(s: &mut Option<String>, max: usize) {
    if let Some(s) = s {
        cut(s, max);
    }
}

fn cut_subject(s: &mut rapp_sec::finding::Subject) {
    use rapp_sec::event::NAME_MAX;
    for v in [&mut s.id, &mut s.name, &mut s.fp8, &mut s.fp] {
        cut_opt(v, NAME_MAX);
    }
}

/// Another computer's `sec_findings` as this one takes it: what the owner said of a finding is this computer's (the
/// state is 新, no 30 天别报, no note), a level that is not 高, 中 or 低 is dropped, texts and names are cut, and counts
/// out of the last 30 days are dropped, so the baseline's start cannot be pushed back.
pub fn clean(mut l: Local, now: u64) -> Local {
    use rapp_sec::event::NAME_MAX;
    let (from, to) = (now.saturating_sub(PEER_BACK), now.saturating_add(PEER_AHEAD));
    let in_range = |hour: &str| time::parse(hour).is_some_and(|t| (from..=to).contains(&t));
    l.findings.retain(|f| level_ok(&f.level));
    for f in &mut l.findings {
        f.state = "新".into();
        f.quiet_until = None;
        f.note = None;
        cut(&mut f.title, TEXT_MAX);
        cut_opt(&mut f.fix, TEXT_MAX);
        cut_opt(&mut f.hint, TEXT_MAX);
        cut_opt(&mut f.target, TEXT_MAX);
        cut_opt(&mut f.scope, NAME_MAX);
        cut_subject(&mut f.subject);
        if let Some(e) = &mut f.effect {
            e.hit.iter_mut().for_each(cut_subject);
        }
        for s in f.scopes.values_mut() {
            cut(s, NAME_MAX);
        }
        for e in &mut f.evidence {
            cut(&mut e.source, NAME_MAX);
        }
        f.by_hour.retain(|h, _| in_range(h));
    }
    l.counts.retain(|c| in_range(&c.hour));
    for c in &mut l.counts {
        for v in [&mut c.fp8, &mut c.ip2, &mut c.kind, &mut c.result] {
            cut(v, NAME_MAX);
        }
        cut_opt(&mut c.name, NAME_MAX);
    }
    for c in &mut l.coverage {
        cut(c, TEXT_MAX);
    }
    l
}

/// Findings of the same device and UTC day as one (spec §4.4), and of the same id; the count of the same id seen by
/// two computers is both counts.
pub fn join_same(found: Vec<Finding>) -> Vec<Finding> {
    let mut order: Vec<String> = Vec::new();
    let mut by: BTreeMap<String, Finding> = BTreeMap::new();
    for f in found {
        let key = match f.subject.fp8.as_deref().filter(|s| !s.is_empty()) {
            Some(p) => format!("{p}|{}", f.first.get(..10).unwrap_or_default()),
            None => f.id.clone(),
        };
        match by.remove(&key) {
            None => {
                order.push(key.clone());
                by.insert(key, f);
            }
            Some(o) => {
                let sources = |x: &Finding| x.evidence.iter().map(|e| e.source.clone()).collect::<BTreeSet<_>>();
                let apart = o.id == f.id && sources(&o).is_disjoint(&sources(&f));
                let total = if apart { o.count.saturating_add(f.count) } else { o.count.max(f.count) };
                let mut hours = o.by_hour.clone();
                for (h, n) in &f.by_hour {
                    let e = hours.entry(h.clone()).or_default();
                    *e = if apart { e.saturating_add(*n) } else { (*e).max(*n) };
                }
                let mut m = finding::merge(o, f);
                m.count = if hours.is_empty() { total } else { hours.values().fold(0u64, |a, n| a.saturating_add(*n)) };
                m.by_hour = hours;
                by.insert(key, m);
            }
        }
    }
    order.into_iter().filter_map(|k| by.remove(&k)).collect()
}

/// The fp8s not to learn: revoked devices, and those with a 高 the owner has not handled (spec §4.3).
pub fn skip_of(d: Option<&Digest>, book: &Book) -> BTreeSet<String> {
    let mut skip: BTreeSet<String> = BTreeSet::new();
    if let Some(d) = d {
        skip.extend(d.devices.iter().filter(|x| x.revoked).map(|x| fp8(&x.fp)));
        skip.extend(d.revoked.iter().map(|r| fp8(&r.fp)));
    }
    skip.extend(
        book.findings
            .iter()
            .filter(|f| f.level == HIGH && !matches!(f.state.as_str(), "正常" | "已处理"))
            .filter_map(|f| f.subject.fp8.clone()),
    );
    skip.retain(|s| !s.is_empty());
    skip
}

/// One run's evidence through the rules, the allow list and the book, then learnt (the family's rules first: what the
/// baseline already has is not new). What was found, as the book has it now.
pub fn fold(ev: &Evidence, k: &Known, book: &mut Book, base: &mut Baseline, allow: &Allow, now: u64, tz_min: i32) -> (Merged, Vec<Finding>) {
    let mut found = Vec::new();
    if let Some(d) = &ev.digest {
        found.extend(scan(d, k, RELAY_SOURCE).findings);
    }
    found.extend(family(&ev.locals, ev.digest.as_ref(), base, now, tz_min, Quiet::default()));
    for l in &ev.locals {
        found.extend(l.findings.iter().cloned());
    }
    let found: Vec<Finding> = join_same(found).into_iter().filter(|f| !allow.covers(f, now)).collect();
    let merged = book.merge(found.clone(), now);
    book.prune(now);
    let counts: Vec<_> = ev.locals.iter().flat_map(|l| l.counts.iter().cloned()).collect();
    base.learn(&counts, ev.digest.as_ref(), tz_min, &skip_of(ev.digest.as_ref(), book));
    let found = found.into_iter().map(|f| book.get(&f.id).cloned().unwrap_or(f)).collect();
    (merged, found)
}

/// Whether a merge has anything to tell.
pub fn told(m: &Merged) -> bool {
    !m.new.is_empty() || !m.raised.is_empty()
}

/// Turning on (spec §4.3, §4.5): the devices in the digest now are known (their 14 days are not started again), and
/// what there is already is learnt: the relay's 48 hours, the ledgers' 30 days. The baseline runs from the earliest.
pub fn prelearn(base: &mut Baseline, d: Option<&Digest>, locals: &[Local], tz_min: i32, now: u64) {
    let counts: Vec<_> = locals.iter().flat_map(|l| l.counts.iter().cloned()).collect();
    let skip = skip_of(d, &Book::default());
    base.learn(&counts, d, tz_min, &skip);
    for dev in d.map(|d| d.devices.as_slice()).unwrap_or_default() {
        let f = fp8(&dev.fp);
        if dev.revoked || f.is_empty() || skip.contains(&f) {
            continue;
        }
        base.devices.entry(f).or_default().mine = true;
    }
    if base.from == 0 {
        base.from = now;
    }
}

/// 「正常」 learns what it said is usual: each rule's address range, or tier.
pub fn learn_ok(base: &mut Baseline, f: &Finding, now: u64) {
    let Some(fp8) = f.subject.fp8.as_deref().filter(|s| !s.is_empty()) else { return };
    let scopes: Vec<String> = f.rule.iter().filter_map(|r| f.scope_of(r)).collect();
    if scopes.is_empty() {
        return;
    }
    let s = base.devices.entry(fp8.to_string()).or_insert_with(|| Seen { first: now, ..Seen::default() });
    for scope in scopes {
        if let Some(t) = tier_named(&scope) {
            s.tiers.insert(t);
        } else if scope.contains('.') || scope.contains(':') {
            s.ip2.insert(scope);
        }
    }
}

/// A finding's button: `ok` (正常 for `days`), `quiet` (30 天别报), `mine` (是我加的) or `seen` (已看).
pub fn act_on(book: &mut Book, allow: &mut Allow, base: &mut Baseline, id: &str, act: &str, days: Option<u32>, now: u64) -> Result<Finding, String> {
    let f = book.get(id).cloned().ok_or(NO_SUCH)?;
    let out = match act {
        "ok" => {
            let days = days.unwrap_or(OK_DAYS);
            if !(1..=3650).contains(&days) {
                return Err("days: 1 to 3650".into());
            }
            allow.ok(&f, days, now);
            learn_ok(base, &f, now);
            book.set_state(id, "正常")
        }
        "quiet" => book.quiet(id, now),
        "mine" => {
            let fp8 = f.subject.fp8.clone().filter(|s| !s.is_empty()).ok_or("no device")?;
            allow.mine(&fp8, now);
            base.mine(&fp8, now);
            book.set_state(id, "已处理")
        }
        "seen" if f.state == "新" => book.set_state(id, "已看"),
        "seen" => book.get(id),
        _ => return Err("act: ok, quiet, mine or seen".into()),
    };
    out.cloned().ok_or_else(|| NO_SUCH.into())
}

/// The other computers' `sec_findings` of the last `since_min` minutes, all at once, each given `wait`.
pub async fn collect(state: &Arc<State>, since_min: u32, wait: Duration) -> (Vec<Local>, Vec<String>) {
    let mine = me(state).device;
    let mut asks = tokio::task::JoinSet::new();
    for h in crate::pipe::known_hosts(&state.home).into_iter().filter(|h| h.id != mine) {
        let state = state.clone();
        asks.spawn(async move {
            let op = Op::SecFindings { since: since_min.clamp(1, super::ops::MAX_SINCE_MIN) };
            let r = match tokio::time::timeout(wait, crate::pipe::request(&state, &h.id, &op)).await {
                Ok(Ok(v)) => Ok(v),
                Ok(Err(e)) => Err(e.as_str().to_string()),
                Err(_) => Err("timeout".to_string()),
            };
            (h.id, h.name, r)
        });
    }
    let mut got = Vec::new();
    while let Some(r) = asks.join_next().await {
        if let Ok(r) = r {
            got.push(r);
        }
    }
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut locals, mut coverage) = (Vec::new(), Vec::new());
    let now = time::now();
    for (id, name, r) in got {
        match answer_of(&name, r).map(|l| clean(l, now)) {
            Ok(mut l) => {
                from_computer(&mut l, &id);
                l.device = Some(id);
                locals.push(l);
            }
            Err(c) => coverage.push(c),
        }
    }
    (locals, coverage)
}

/// Another computer's findings say they are of it, by its ID as the family's rules do: its 「本机」 is not this one's,
/// and the same finding of two computers adds up (`join_same`).
pub fn from_computer(l: &mut Local, id: &str) {
    for e in l.findings.iter_mut().flat_map(|f| f.evidence.iter_mut()) {
        e.source = if e.source == ledger::SOURCE { id.to_string() } else { format!("{id} {}", e.source) };
    }
}

/// This computer's own ledger of the last `secs`.
async fn own(state: &Arc<State>, secs: u64) -> Local {
    let ledger = state.sec_ledger.clone();
    let since = time::now().saturating_sub(secs);
    let mut l = tokio::task::spawn_blocking(move || ledger.local(since)).await.unwrap_or_default();
    l.device = Some(me(state).device);
    l
}

/// The minutes since the others were last asked (a day the first time).
fn since_last(collected: u64, now: u64) -> u32 {
    if collected == 0 {
        return 1440;
    }
    u32::try_from(now.saturating_sub(collected) / 60 + 1).unwrap_or(u32::MAX).clamp(1, super::ops::MAX_SINCE_MIN)
}

/// What this machine knows of the family, with when the check was turned on and the devices said 「是我加的」.
fn known_for(mut k: Known, s: &Schedule, d: Option<&Digest>, allow: &Allow) -> Known {
    k.since = (s.since > 0).then_some(s.since);
    for dev in d.map(|d| d.devices.as_slice()).unwrap_or_default() {
        if allow.is_mine(&fp8(&dev.fp)) {
            k.mine.insert(dev.fp.clone());
        }
    }
    k
}

/// One run: `busy` while another is going on.
pub async fn run(state: &Arc<State>, why: Run) -> Result<Report, String> {
    let _busy = Busy::take().ok_or(BUSY)?;
    let dir = ledger::dir(&state.home);
    let tz = notify::tz_min();
    let sched = sched::load(&dir);
    let (digest, mut coverage, relay_failed) = split(fetch(state, DIGEST_MIN).await);
    let mut locals = vec![own(state, LOCAL_SECS).await];
    let asked = matches!(why, Run::Collect | Run::Now);
    let since = since_last(load_saved(&dir).collected, time::now());
    if asked {
        let (more, cov) = collect(state, since, PEER_WAIT).await;
        locals.extend(more);
        coverage.extend(cov);
    }
    for l in &locals {
        coverage.extend(l.coverage.iter().cloned());
    }
    let now = time::now();
    let (k, d) = (known(state), dir.clone());
    let (merged, found, book, wrote) = blocking(move || {
        let _g = files();
        let mut book = load_book(&d);
        let mut base = load_baseline(&d);
        let allow = load_allow(&d);
        let k = known_for(k, &sched, digest.as_ref(), &allow);
        let ev = Evidence { digest, locals };
        let (merged, found) = fold(&ev, &k, &mut book, &mut base, &allow, now, tz);
        let wrote = save_book(&d, &book).and(write_json(&d, BASELINE, &base));
        (merged, found, book, wrote)
    })
    .await;
    let mut saved = load_saved(&dir);
    if ev_digest_ok(relay_failed, &coverage) {
        saved.last.insert("digest".into(), time::format(now));
    }
    if asked {
        saved.collected = now;
        saved.last.insert("collect".into(), time::format(now));
    }
    if let Err(e) = &wrote {
        coverage.push(format!("发现没写进去（{e}）"));
    }
    saved.coverage = coverage.clone();
    saved.fails = if relay_failed || wrote.is_err() { saved.fails.saturating_add(1) } else { 0 };
    let fails = saved.fails;
    write_status(state, saved).await;
    notify::down(state, fails).await;
    if told(&merged) {
        notify::after(state, &merged, &book).await;
        super::crew::after(state, &merged, &book).await;
    }
    Ok(Report { findings: found, coverage })
}

/// Whether the relay part ran: it answered (an old relay or none is not a run of it).
fn ev_digest_ok(failed: bool, coverage: &[String]) -> bool {
    !failed && !coverage.iter().any(|c| c == super::NO_RELAY || c == super::OLD_RELAY || c == super::LIMITED)
}

/// Turning on: learns what there is already (in the background; a run waits for it).
pub async fn prelearn_now(state: Arc<State>) {
    let Some(_busy) = Busy::take() else { return };
    let dir = ledger::dir(&state.home);
    let (digest, _, _) = split(fetch(&state, PRELEARN_DIGEST_MIN).await);
    let mut locals = vec![own(&state, u64::from(PRELEARN_MIN) * 60).await];
    let (more, _) = collect(&state, PRELEARN_MIN, PRELEARN_WAIT).await;
    locals.extend(more);
    let now = time::now();
    let d = dir.clone();
    blocking(move || {
        let _g = files();
        let mut base = load_baseline(&d);
        prelearn(&mut base, digest.as_ref(), &locals, notify::tz_min(), now);
        let _ = write_json(&d, BASELINE, &base);
    })
    .await;
    let mut saved = load_saved(&dir);
    saved.collected = now;
    write_status(&state, saved).await;
}

/// `sec_status`'s answer. A computer that does not sum up asks the center service who does.
pub async fn status(state: &Arc<State>) -> Value {
    let dir = ledger::dir(&state.home);
    let mut saved = load_saved(&dir);
    if !saved.me && crate::center_doc::has_center(state) {
        if let Ok(Ok((_, data))) = tokio::time::timeout(Duration::from_secs(5), crate::center_doc::get_doc(state, sched::DOC)).await {
            saved.holder = sched::holder_of(&data);
        }
    }
    let center = crate::center_doc::has_center(state);
    let (mine, names) = (me(state), name_of(state));
    let mut v = blocking(move || {
        let now = time::now();
        let on = sched::load(&dir).on;
        saved.refresh(on, &mine, center, &load_book(&dir), &load_baseline(&dir), now, notify::tz_min(), &names);
        saved.status()
    })
    .await;
    super::crew::status_into(state, &mut v);
    // The relay's list of revoked fingerprints, as last pushed (P4 plan design 3), for the device list's 「已吊销」.
    v["revoked"] = json!(super::revoke::load_revoked(&state.home));
    v
}

fn level_ok(l: &str) -> bool {
    [HIGH, MEDIUM, LOW].contains(&l)
}

/// The findings last seen within `days` (at `level`, or all), newest first.
pub fn listed(book: &Book, days: u32, level: Option<&str>, now: u64) -> Vec<Finding> {
    let from = now.saturating_sub(u64::from(days) * DAY);
    let mut out: Vec<Finding> = book
        .findings
        .iter()
        .filter(|f| time::parse(&f.last).is_some_and(|t| t >= from))
        .filter(|f| level.is_none_or(|l| f.level == l))
        .cloned()
        .collect();
    out.sort_by(|a, b| b.last.cmp(&a.last));
    out
}

/// `findings` in at most `max` bytes of JSON, in their order: the oldest 低 go first, then the oldest 中, a 高 only
/// when nothing else is left. How many went.
pub fn fit_list(findings: &mut Vec<Finding>, max: usize) -> usize {
    let sizes: Vec<usize> = findings.iter().map(|f| serde_json::to_vec(f).map_or(0, |v| v.len() + 1)).collect();
    let mut total = sizes.iter().sum::<usize>() + 2;
    if total <= max {
        return 0;
    }
    let mut order: Vec<usize> = (0..findings.len()).collect();
    order.sort_by(|&a, &b| finding::rank(&findings[a].level).cmp(&finding::rank(&findings[b].level)).then(findings[a].last.cmp(&findings[b].last)));
    let mut gone = vec![false; findings.len()];
    let mut n = 0;
    for i in order {
        if total <= max {
            break;
        }
        gone[i] = true;
        total = total.saturating_sub(sizes[i]);
        n += 1;
    }
    let mut i = 0;
    findings.retain(|_| {
        i += 1;
        !gone[i - 1]
    });
    n
}

/// `sec_ls`: `{findings, allow, status}`; with `cut` (how many) when not all fit in a reply, which the status's
/// coverage says too.
pub async fn ls(state: &Arc<State>, days: Option<u32>, level: Option<&str>) -> Value {
    let days = days.unwrap_or(LS_DAYS);
    if !(1..=LS_MAX_DAYS).contains(&days) {
        return err(&format!("days: 1 to {LS_MAX_DAYS}"));
    }
    if level.is_some_and(|l| !level_ok(l)) {
        return err("level: 高, 中 or 低");
    }
    let dir = ledger::dir(&state.home);
    let now = time::now();
    let level = level.map(str::to_string);
    let (mut findings, allow) = blocking(move || {
        let _g = files();
        let mut allow = load_allow(&dir);
        allow.prune(now);
        (listed(&load_book(&dir), days, level.as_deref(), now), allow)
    })
    .await;
    let room = LS_MAX.saturating_sub(serde_json::to_vec(&allow.items).map_or(0, |v| v.len()) + LS_STATUS_ROOM);
    let cut = fit_list(&mut findings, room);
    let mut st = status(state).await;
    if cut > 0 {
        if let Some(c) = st["coverage"].as_array_mut() {
            c.push(json!(format!("发现太多，较早的 {cut} 条没列出来")));
        }
    }
    let mut v = json!({"findings": findings, "allow": allow.items, "status": st});
    if cut > 0 {
        v["cut"] = json!(cut);
    }
    ok(v)
}

/// `sec_show`: `{finding}`, null when there is none of that id.
pub async fn show(state: &State, id: &str) -> Value {
    let (dir, id) = (ledger::dir(&state.home), id.to_string());
    blocking(move || ok(json!({"finding": load_book(&dir).get(&id)}))).await
}

/// A finding's button (`sec_ok`, `sec_quiet`, `sec_act`): `{finding}`.
pub async fn act(state: &Arc<State>, id: &str, what: &str, days: Option<u32>) -> Value {
    let dir = ledger::dir(&state.home);
    let (d, i, w) = (dir.clone(), id.to_string(), what.to_string());
    let r = blocking(move || {
        let _g = files();
        let (mut book, mut allow, mut base) = (load_book(&d), load_allow(&d), load_baseline(&d));
        act_on(&mut book, &mut allow, &mut base, &i, &w, days, time::now()).and_then(|f| {
            save_book(&d, &book)?;
            write_json(&d, notify::ALLOW, &allow)?;
            write_json(&d, BASELINE, &base)?;
            Ok(f)
        })
    })
    .await;
    match r {
        Ok(f) => {
            write_status(state, load_saved(&dir)).await;
            // Handled: its 「有 N 件要你看」 goes.
            if matches!(what, "ok" | "mine" | "quiet") {
                notify::clear(state, id).await;
            }
            ok(json!({"finding": f}))
        }
        Err(e) => err(&e),
    }
}

/// Whether `s` is a fingerprint's first 8 hex digits.
pub fn is_fp8(s: &str) -> bool {
    s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `sec_mine {fp8}`: the device is the owner's (spec §6.5 是我加的).
pub fn mine(state: &State, fp8: &str) -> Value {
    let fp8 = fp8.to_ascii_lowercase();
    if !is_fp8(&fp8) {
        return err("fp8: the first 8 hex digits of the fingerprint");
    }
    let dir = ledger::dir(&state.home);
    let now = time::now();
    let _g = files();
    let (mut allow, mut base) = (load_allow(&dir), load_baseline(&dir));
    allow.mine(&fp8, now);
    base.mine(&fp8, now);
    match write_json(&dir, notify::ALLOW, &allow).and(write_json(&dir, BASELINE, &base)) {
        Ok(()) => ok(json!({})),
        Err(e) => err(&e),
    }
}

/// A run asked for now (`sec_scan` here or from another device): `{report, status}`; `busy` while one runs.
pub async fn scan_now(state: &Arc<State>) -> Value {
    match run(state, Run::Now).await {
        Ok(report) => ok(json!({"report": report, "status": status(state).await})),
        Err(e) if e == BUSY => json!({"ok": false, "error": BUSY}),
        Err(e) => err(&e),
    }
}

/// `sec_scan` from another device: a run here when this computer sums up, else who does.
pub async fn scan_for_peer(state: &Arc<State>) -> Value {
    if summing(state) {
        return scan_now(state).await;
    }
    let st = status(state).await;
    json!({"ok": false, "error": "not_summarizer", "summarizer": st["summarizer"]})
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_sec::event::Event;

    const T0: u64 = 1_798_592_400; // 2026-12-30T01:00:00Z
    const FP8: &str = "deadbeef";

    /// Three wrong passwords of one device on computer `device`: an L7.
    fn guessed(device: &str, t: u64) -> Local {
        let events: Vec<Event> = (0..3)
            .map(|i| {
                let mut e = Event::new(&time::format(t + 60 * i), "trust");
                (e.fp8, e.peer, e.result, e.reason) = (Some(FP8.into()), Some("27.38.1.2:5000".into()), Some("refused".into()), Some("bad password".into()));
                e
            })
            .collect();
        let mut l = rapp_sec::local::local(&events, t.saturating_sub(DAY), device);
        l.device = Some(device.into());
        l
    }

    fn ev(locals: Vec<Local>) -> Evidence {
        Evidence { digest: None, locals }
    }

    fn run_once(e: &Evidence, book: &mut Book, base: &mut Baseline, allow: &Allow, now: u64) -> Merged {
        fold(e, &Known::default(), book, base, allow, now, 480).0
    }

    #[test]
    fn ten_quiet_rounds_send_nothing() {
        // Review focus 1: runs every 15 minutes over overlapping windows see the same thing again.
        let e = ev(vec![guessed("111111111", T0)]);
        let (mut book, mut base, allow) = (Book::default(), Baseline::default(), Allow::default());
        let first = run_once(&e, &mut book, &mut base, &allow, T0 + 600);
        assert!(told(&first), "the first round finds it");
        let count = book.findings[0].count;
        for i in 1..=10 {
            let m = run_once(&e, &mut book, &mut base, &allow, T0 + 600 + i * 900);
            assert!(!told(&m), "round {i}: {m:?}");
        }
        assert_eq!(book.findings.len(), 1);
        assert_eq!(book.findings[0].count, count, "the count does not grow");
    }

    #[test]
    fn another_computers_findings_name_it() {
        let mut l = Local { findings: guessed("x", T0).findings, ..Local::default() };
        for f in &mut l.findings {
            f.evidence[0].source = ledger::SOURCE.into();
            f.evidence.push(rapp_sec::finding::Evidence { source: ledger::PRELOGIN_SOURCE.into(), date: "2026-12-30".into(), n: 1 });
        }
        from_computer(&mut l, "222222222");
        let sources: Vec<&str> = l.findings[0].evidence.iter().map(|e| e.source.as_str()).collect();
        assert_eq!(sources, ["222222222", "222222222 登录前那份账"]);
        // Two computers' 本机 are two: the same finding adds up.
        let mut a = Local { findings: guessed("x", T0).findings, ..Local::default() };
        let mut b = a.clone();
        for f in a.findings.iter_mut().chain(b.findings.iter_mut()) {
            f.evidence[0].source = ledger::SOURCE.into();
        }
        from_computer(&mut b, "222222222");
        let n = a.findings[0].count;
        let one = join_same(a.findings.into_iter().chain(b.findings).collect());
        assert_eq!(one[0].count, 2 * n);
    }

    #[test]
    fn old_peer_is_in_coverage() {
        assert_eq!(answer_of("PodcastMan", Ok(rapp_net::line::err("unknown op"))), Err("PodcastMan 还没升级".into()));
        assert_eq!(answer_of("PodcastMan", Ok(rapp_net::line::err("bad request"))), Err("PodcastMan 还没升级".into()));
        assert_eq!(answer_of("PodcastMan", Err("offline".into())), Err("PodcastMan 没查到（连不上）".into()));
        assert_eq!(answer_of("PodcastMan", Ok(rapp_net::line::err("not allowed"))), Err("PodcastMan 没查到（not allowed）".into()));
        let mut l = guessed("222222222", T0);
        l.coverage = vec!["登录前那份账读不到".into()];
        let got = answer_of("PodcastMan", Ok(json!({"ok": true, "local": l}))).unwrap();
        assert_eq!(got.findings.len(), 1);
        assert_eq!(got.coverage, ["PodcastMan：登录前那份账读不到"]);
        assert!(answer_of("PodcastMan", Ok(json!({"ok": true, "local": 1}))).unwrap_err().contains("看不懂"));
    }

    #[test]
    fn old_relay_still_runs() {
        // Spec §10 item 12: the relay does not know audit_digest; the computers' part goes on.
        let (d, coverage, failed) = split(Got::Old);
        assert!(d.is_none() && !failed);
        assert!(coverage[0].contains("中继还没升级"));
        assert!(!ev_digest_ok(failed, &coverage));
        let e = Evidence { digest: d, locals: vec![guessed("111111111", T0)] };
        let (mut book, mut base) = (Book::default(), Baseline::default());
        let (m, found) = fold(&e, &Known::default(), &mut book, &mut base, &Allow::default(), T0 + 600, 0);
        assert_eq!(m.new.len(), 1);
        assert!(found[0].rule.iter().any(|r| r == "L7"));
        let (_, _, failed) = split(Got::Failed("timed out".into()));
        assert!(failed, "a relay that does not answer is a failed round");
    }

    #[test]
    fn same_finding_of_two_computers_adds_up() {
        let (a, b) = (guessed("111111111", T0), guessed("222222222", T0));
        let n = a.findings[0].count;
        assert_eq!(a.findings[0].id, b.findings[0].id, "the id is the device's and the day's");
        let one = join_same(a.findings.iter().chain(&b.findings).cloned().collect());
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].count, 2 * n);
        // The same computer twice (overlapping windows) is not.
        let again = join_same(a.findings.iter().chain(&a.findings).cloned().collect());
        assert_eq!(again[0].count, n);
    }

    #[test]
    fn allowed_findings_are_left_out() {
        let e = ev(vec![guessed("111111111", T0)]);
        let (mut book, mut base, mut allow) = (Book::default(), Baseline::default(), Allow::default());
        run_once(&e, &mut book, &mut base, &allow, T0 + 600);
        let f = book.findings[0].clone();
        allow.ok(&f, 90, T0 + 700);
        let mut fresh = Book::default();
        let m = run_once(&e, &mut fresh, &mut base, &allow, T0 + 900);
        assert!(!told(&m) && fresh.findings.is_empty(), "{fresh:?}");
        // 90 days on, it is told again.
        let m = run_once(&e, &mut fresh, &mut base, &allow, T0 + 700 + 91 * DAY);
        assert!(told(&m));
    }

    #[test]
    fn ok_learns_the_scope() {
        let e = ev(vec![guessed("111111111", T0)]);
        let (mut book, mut base, mut allow) = (Book::default(), Baseline::default(), Allow::default());
        run_once(&e, &mut book, &mut base, &allow, T0 + 600);
        let id = book.findings[0].id.clone();
        let rule = book.findings[0].rule[0].clone();
        book.findings[0].scopes = [(rule.clone(), "112.97.x.x".to_string())].into();
        let f = act_on(&mut book, &mut allow, &mut base, &id, "ok", None, T0 + 700).unwrap();
        assert_eq!(f.state, "正常");
        assert!(base.devices[FP8].ip2.contains("112.97.x.x"), "{base:?}");
        assert!(allow.covers(&f, T0 + 800));
        book.findings[0].scopes = [(rule, "term".to_string())].into();
        act_on(&mut book, &mut allow, &mut base, &id, "ok", Some(30), T0 + 700).unwrap();
        assert!(base.devices[FP8].tiers.contains(&rapp_sec::Tier::Term));
        // The other buttons.
        let q = act_on(&mut book, &mut allow, &mut base, &id, "quiet", None, T0).unwrap();
        assert!(q.quiet_until.is_some());
        assert_eq!(act_on(&mut book, &mut allow, &mut base, &id, "seen", None, T0).unwrap().state, "正常", "seen does not undo 正常");
        let m = act_on(&mut book, &mut allow, &mut base, &id, "mine", None, T0).unwrap();
        assert_eq!(m.state, "已处理");
        assert!(allow.is_mine(FP8) && base.devices[FP8].mine);
        assert_eq!(act_on(&mut book, &mut allow, &mut base, "nope", "ok", None, T0), Err(NO_SUCH.into()));
        assert!(act_on(&mut book, &mut allow, &mut base, &id, "revoke", None, T0).is_err());
        assert!(act_on(&mut book, &mut allow, &mut base, &id, "ok", Some(0), T0).is_err());
    }

    #[test]
    fn turning_on_prelearns_and_knows_the_family() {
        let long_ago = T0 - 20 * DAY;
        let count: rapp_sec::Count = serde_json::from_value(json!({
            "hour": time::format(long_ago), "fp8": "aaaaaaaa", "ip2": "27.38.x.x", "kind": "term", "result": "ok", "n": 2
        }))
        .unwrap();
        let l = Local { device: Some("111111111".into()), counts: vec![count], ..Local::default() };
        let d: Digest = serde_json::from_value(json!({
            "since": time::format(T0 - 2 * DAY),
            "devices": [
                {"fp": "bbbbbbbb".repeat(8), "id": "222222222", "enrolled_at": "2026-01-01T00:00:00Z"},
                {"fp": "cccccccc".repeat(8), "id": "333333333", "revoked": true}
            ]
        }))
        .unwrap();
        let mut base = Baseline::default();
        prelearn(&mut base, Some(&d), &[l], 480, T0);
        assert_eq!(base.from, long_ago - long_ago % 3600, "from the earliest of the data");
        assert!(base.ready(T0), "20 days learnt already");
        assert!(base.devices["aaaaaaaa"].tiers.contains(&rapp_sec::Tier::Term));
        assert!(base.devices["bbbbbbbb"].mine, "in the family now: known");
        assert!(base.learned("bbbbbbbb", T0), "its 14 days are not started again");
        assert!(!base.devices.contains_key("cccccccc"), "a revoked device is not learnt");
        // Nothing to learn from: the 14 days start now.
        let mut empty = Baseline::default();
        prelearn(&mut empty, None, &[], 0, T0);
        assert_eq!(empty.from, T0);
        assert!(!empty.ready(T0));
    }

    #[test]
    fn listed_by_days_and_level() {
        let e = ev(vec![guessed("111111111", T0)]);
        let (mut book, mut base) = (Book::default(), Baseline::default());
        run_once(&e, &mut book, &mut base, &Allow::default(), T0 + 600);
        let level = book.findings[0].level.clone();
        assert_eq!(listed(&book, 7, None, T0 + DAY).len(), 1);
        assert_eq!(listed(&book, 7, Some(&level), T0 + DAY).len(), 1);
        assert_eq!(listed(&book, 7, Some(if level == HIGH { LOW } else { HIGH }), T0 + DAY).len(), 0);
        assert_eq!(listed(&book, 7, None, T0 + 8 * DAY).len(), 0);
        assert!(is_fp8("90b4b70c") && !is_fp8("90b4b70") && !is_fp8("90b4b70z"));
    }

    #[test]
    fn peer_answers_are_not_trusted_as_is() {
        let mut l = guessed("222222222", T0);
        {
            let f = &mut l.findings[0];
            f.state = "正常".into();
            f.quiet_until = Some(time::format(T0 + 30 * DAY));
            f.note = Some("别管".into());
            f.title = "长".repeat(500);
            f.fix = Some("修".repeat(500));
            f.hint = Some("提".repeat(500));
            f.subject.name = Some("名".repeat(500));
        }
        let mut odd = l.findings[0].clone();
        odd.id = "odd".into();
        odd.level = "紧急".into();
        l.findings.push(odd);
        let count = |hour: u64| -> rapp_sec::Count {
            serde_json::from_value(json!({
                "hour": time::format(hour), "fp8": "aaaaaaaa", "ip2": "27.38.x.x", "kind": "term", "result": "ok", "n": 1, "name": "n".repeat(500)
            }))
            .unwrap()
        };
        let now = T0 + 600;
        l.counts = vec![count(T0 - 3600), count(now - 40 * DAY), count(now + 3 * 3600), count(0)];
        let got = clean(l, now);
        assert_eq!(got.findings.len(), 1, "a level that is not 高, 中 or 低 is dropped");
        let f = &got.findings[0];
        assert_eq!((f.state.as_str(), &f.quiet_until, &f.note), ("新", &None, &None), "the owner's say is this computer's");
        assert_eq!(f.title.chars().count(), 200);
        assert_eq!(f.fix.as_ref().unwrap().chars().count(), 200);
        assert_eq!(f.hint.as_ref().unwrap().chars().count(), 200);
        assert_eq!(f.subject.name.as_ref().unwrap().chars().count(), 64);
        assert_eq!(got.counts.len(), 1, "hours out of the last 30 days are dropped: {:?}", got.counts);
        assert_eq!(got.counts[0].name.as_ref().unwrap().chars().count(), 64);
        // The baseline cannot be pushed back.
        let mut base = Baseline::default();
        prelearn(&mut base, None, &[got], 480, now);
        assert!(base.from >= now - 30 * DAY, "{}", base.from);
    }

    #[test]
    fn a_long_list_is_cut_low_first() {
        let at = |level: &str, h: u64| {
            let mut f = guessed("111111111", T0).findings.remove(0);
            (f.id, f.level, f.last, f.title) = (format!("{level}{h}"), level.to_string(), time::format(T0 + h * 3600), "x".repeat(20_000));
            f
        };
        let all = vec![at(HIGH, 1), at(MEDIUM, 5), at(LOW, 4), at(MEDIUM, 3), at(LOW, 2), at(HIGH, 0)];
        let ids = |l: &[Finding]| l.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
        let mut l = all.clone();
        assert_eq!(fit_list(&mut l, 10 << 20), 0);
        assert_eq!(l, all);
        let mut l = all.clone();
        assert_eq!(fit_list(&mut l, 85_000), 2);
        assert_eq!(ids(&l), [format!("{HIGH}1"), format!("{MEDIUM}5"), format!("{MEDIUM}3"), format!("{HIGH}0")], "the 低 go first, the order is kept");
        let mut l = all.clone();
        assert_eq!(fit_list(&mut l, 45_000), 4);
        assert_eq!(ids(&l), [format!("{HIGH}1"), format!("{HIGH}0")], "then the 中, the oldest first");
        let mut l = all;
        assert_eq!(fit_list(&mut l, 25_000), 5, "a 高 only when nothing else is left");
        assert_eq!(ids(&l), [format!("{HIGH}1")]);
        const { assert!(LS_MAX <= 900 * 1024) };
    }

    #[tokio::test]
    async fn file_work_runs_off_the_workers() {
        assert_eq!(blocking(|| 2).await, 2);
        let r = tokio::spawn(blocking(|| -> u8 { panic!("boom") })).await;
        assert!(r.unwrap_err().is_panic(), "a panic in it goes on in the caller");
    }

    #[test]
    fn status_names_the_summarizer() {
        let me = Who { device: "1".into(), name: "M4".into() };
        let names = |id: &str| if id == "2" { "PodcastMan".to_string() } else { id.to_string() };
        let (book, base) = (Book::default(), Baseline::default());
        let mut s = Saved { holder: Some(Holder { device: "2".into(), until: T0 + 100 }), ..Saved::default() };
        s.refresh(false, &me, true, &book, &base, T0, 0, &names);
        let v = s.status();
        assert_eq!(v["summarizer"], json!({"device": "2", "name": "PodcastMan"}));
        assert_eq!(v["on"], false);
        assert_eq!(v["me"], false);
        s.refresh(false, &me, true, &book, &base, T0 + 200, 0, &names);
        assert_eq!(s.status()["summarizer"], Value::Null, "the lease ran out: nobody checks");
        s.me = true;
        s.refresh(false, &me, true, &book, &base, T0, 0, &names);
        assert!(!s.me, "off is not summing up");
        for k in ["on", "me", "summarizer", "last", "fails", "coverage", "yesterday", "open", "learning"] {
            assert!(s.status().get(k).is_some(), "{k}");
        }
        assert!(s.status().get("holder").is_none(), "the engine's own fields stay in the file");
    }
}
