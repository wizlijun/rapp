//! The device's own records (AI usage spec §9): tasks with their working segments and per-day, per-model usage
//! (`tasks.jsonl`, kept 90 days), and one summary row per local day (`daily.jsonl`, kept 2 years). Costs are counted
//! in US dollars as the usage comes in (`price.rs`), so a later price table never changes them.

use super::adapters::{Ev, Meta, Provider};
use super::price::{self, Tokens};
use super::time;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Events further apart than this are not one stretch of work (the agent was waiting for someone).
pub const GAP: i64 = 5 * 60;
/// A stretch with a single event counts as this long.
pub const MIN_SEG: i64 = 60;
/// A turn a timer started (`Ev::wake`) that ended sooner than this after it began was a look and back to sleep: no
/// work (work-time rules spec §3).
pub const WAKE_MIN: i64 = 2 * 60;
pub const KEEP_TASK_DAYS: i64 = 90;
pub const KEEP_DAILY_DAYS: i64 = 730;

/// Tokens and their cost, for one model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Use {
    #[serde(flatten)]
    pub tokens: Tokens,
    #[serde(default)]
    pub usd: f64,
    /// Some of the tokens are of a model the price table does not have.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unpriced: bool,
}

impl Use {
    pub fn add(&mut self, o: &Use) {
        self.tokens.add(&o.tokens);
        self.usd += o.usd;
        self.unpriced |= o.unpriced;
    }

    fn of(model: &str, t: &Tokens) -> Use {
        match price::of(model) {
            Some(p) => Use { tokens: *t, usd: price::cost(&p, t), unpriced: false },
            None => Use { tokens: *t, usd: 0.0, unpriced: true },
        }
    }
}

/// Whose team a task counts for (Host profile spec §4.2): recorded once, never changed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Crew {
    /// It ran in the Host Agent terminal.
    #[serde(rename = "self")]
    Own,
    /// It ran in a terminal the Host opened.
    #[serde(rename = "child")]
    Child,
}

/// One agent session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub provider: String,
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The label of the rapp terminal it ran in, which names it before its own title (decision D4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub start: i64,
    pub last: i64,
    /// Stretches of work, sorted and apart by more than `GAP`; `(t, t)` is a single event. Turns a timer started are
    /// not in here but in `wakes`.
    #[serde(default)]
    pub segs: Vec<(i64, i64)>,
    /// Stretches of turns a timer started: `(turn, start, end)`, sorted. One joins only the events of its own turn not
    /// more than `GAP` apart; a turn's stretches count only when it ran `WAKE_MIN` or longer (work-time rules spec §3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wakes: Vec<(i64, i64, i64)>,
    /// Local day → model → usage.
    #[serde(default)]
    pub days: BTreeMap<String, BTreeMap<String, Use>>,
    /// The part of it its subtasks used (all models).
    #[serde(default, skip_serializing_if = "is_default")]
    pub sub: Use,
    /// The Host's team, when it ran in the Host's terminals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crew: Option<Crew>,
    /// When its own latest usage was (not a subtask's) and the model of it: the model it is on now, which a switch in
    /// the middle of a session changes at once (SF-261211-02: the Host card's title).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<(i64, String)>,
    /// The rapp terminal it was last seen running in (`term:pty:<key>`), kept after it ends; none when that was never known
    /// for sure (SF-261213-07).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran_in: Option<String>,
}

/// How long each timer's turn ran: from when it began to its last event.
fn turn_lengths(wakes: &[(i64, i64, i64)]) -> BTreeMap<i64, i64> {
    let mut out: BTreeMap<i64, i64> = BTreeMap::new();
    for &(t, s, e) in wakes {
        let first = s.min(t);
        let len = out.entry(t).or_insert(0);
        *len = (*len).max(e - first);
    }
    out
}

fn is_default(u: &Use) -> bool {
    *u == Use::default()
}

impl Task {
    fn touch(&mut self, at: i64) {
        self.start = if self.segs.is_empty() && self.wakes.is_empty() { at } else { self.start.min(at) };
        self.last = self.last.max(at);
    }

    fn add_time(&mut self, at: i64) {
        self.touch(at);
        self.segs.push((at, at));
        self.segs.sort();
        let mut merged: Vec<(i64, i64)> = Vec::with_capacity(self.segs.len());
        for (s, e) in self.segs.drain(..) {
            match merged.last_mut() {
                Some(m) if s - m.1 <= GAP => m.1 = m.1.max(e),
                _ => merged.push((s, e)),
            }
        }
        self.segs = merged;
    }

    /// An event of the turn a timer started at `turn`: it joins only its own turn's stretches, never the others'.
    fn add_wake(&mut self, turn: i64, at: i64) {
        self.touch(at);
        self.wakes.push((turn, at, at));
        self.wakes.sort();
        let mut merged: Vec<(i64, i64, i64)> = Vec::with_capacity(self.wakes.len());
        for (t, s, e) in self.wakes.drain(..) {
            match merged.last_mut() {
                Some(m) if m.0 == t && s - m.2 <= GAP => m.2 = m.2.max(e),
                _ => merged.push((t, s, e)),
            }
        }
        // A look too short to count that can no longer grow is not kept, or a timer every few minutes would swell it. Only
        // the session's own file brings a timer's events, in order, so it is judged against the latest of them (not
        // `last`, which other files' events, read in no order, move: a subagent's).
        let latest = merged.iter().map(|w| w.2).max().unwrap_or(at);
        let ran = turn_lengths(&merged);
        merged.retain(|&(t, _, e)| ran[&t] >= WAKE_MIN || e + GAP >= latest);
        self.wakes = merged;
    }

    /// The stretches as they count, sorted and apart: each of `segs`, and each stretch of a timer's turn that ran
    /// `WAKE_MIN` or longer, at least `MIN_SEG` long.
    pub fn spans(&self) -> Vec<(i64, i64)> {
        let mut out: Vec<(i64, i64)> = self.segs.iter().map(|&(s, e)| (s, e.max(s + MIN_SEG))).collect();
        if self.wakes.is_empty() {
            return out;
        }
        let ran = turn_lengths(&self.wakes);
        out.extend(self.wakes.iter().filter(|w| ran[&w.0] >= WAKE_MIN).map(|&(_, s, e)| (s, e.max(s + MIN_SEG))));
        out.sort();
        let mut merged: Vec<(i64, i64)> = Vec::with_capacity(out.len());
        for (s, e) in out {
            match merged.last_mut() {
                Some(m) if s <= m.1 => m.1 = m.1.max(e),
                _ => merged.push((s, e)),
            }
        }
        merged
    }

    /// Seconds of work within `[a, b)`.
    pub fn work_in(&self, a: i64, b: i64) -> i64 {
        self.spans().into_iter().map(|(s, e)| (e.min(b) - s.max(a)).max(0)).sum()
    }

    pub fn total(&self) -> Use {
        let mut u = Use::default();
        for models in self.days.values() {
            for m in models.values() {
                u.add(m);
            }
        }
        u
    }

    pub fn id(&self) -> String {
        format!("{}:{}", self.provider, self.session)
    }

    /// The local days it touched: its usage and its stretches.
    fn dates(&self) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = self.days.keys().cloned().collect();
        for (s, e) in self.spans() {
            let mut d = time::day(s);
            let last = time::day(e - 1);
            for _ in 0..400 {
                out.insert(d.clone());
                if d >= last {
                    break;
                }
                match time::bounds(&d) {
                    Some((_, end)) => d = time::day(end),
                    None => break,
                }
            }
        }
        out
    }

    /// The task as sent (`ai_usage_tasks`); `provider_usd`: whether its cost means anything (`plan` not `none`).
    pub fn json(&self, with_cost: bool) -> Value {
        let total = self.total();
        let mut by_model: BTreeMap<&str, Use> = BTreeMap::new();
        for models in self.days.values() {
            for (m, u) in models {
                by_model.entry(m).or_default().add(u);
            }
        }
        let project = self.cwd.as_deref().and_then(|c| Path::new(c).file_name()).map(|n| n.to_string_lossy().into_owned());
        let mut v = json!({
            "id": self.id(), "provider": self.provider, "title": self.label.as_ref().or(self.title.as_ref()), "project": project, "cwd": self.cwd,
            "start": self.start, "last": self.last, "work_min": self.work_in(i64::MIN / 2, i64::MAX / 2) as f64 / 60.0,
            "segments": self.spans(), "tokens": total.tokens.json(),
            "by_model": by_model.iter().map(|(m, u)| model_json(&self.provider, m, u, with_cost)).collect::<Vec<_>>(),
        });
        if with_cost {
            v["cost"] = cost_json(&total);
        }
        if let Some(c) = self.crew {
            v["crew"] = json!(c);
        }
        if let Some((_, m)) = &self.model {
            v["model"] = json!(m);
        }
        if let Some(t) = &self.ran_in {
            v["ran_in"] = json!(t);
        }
        if self.sub != Use::default() {
            v["subtasks"] = json!({"tokens": self.sub.tokens.json(), "usd": with_cost.then_some(self.sub.usd)});
        }
        v
    }
}

fn cost_json(u: &Use) -> Value {
    // No tokens (agy, whose tokens cannot be read) or no price: 「—」, not 0.
    if u.tokens.is_empty() || (u.unpriced && u.usd == 0.0) {
        Value::Null
    } else {
        json!(round2(u.usd))
    }
}

fn model_json(provider: &str, model: &str, u: &Use, with_cost: bool) -> Value {
    let mut v = json!({"provider": provider, "model": model, "tokens": u.tokens.json()});
    if with_cost {
        v["usd"] = if u.unpriced { Value::Null } else { json!(round2(u.usd)) };
    }
    v
}

/// Costs are kept to a hundredth of a cent: rounded for showing, not before summing (`-0.0` normalised to `0.0`).
pub fn round2(x: f64) -> f64 {
    let r = (x * 10_000.0).round() / 10_000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Terminal bindings preserved across a provider rescan: `(crew, label, ran_in)`.
pub type KeptLink = (Option<Crew>, Option<String>, Option<String>);

/// One local day of the Host's team (`Store::crew_row`): working time, tokens and cost in US dollars.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CrewDay {
    pub work_min: u64,
    pub busy_min: u64,
    /// The part of `work_min` the Host did itself.
    pub self_min: u64,
    pub tasks: u64,
    pub tokens: u64,
    /// Priced models only (`partial` says some were not).
    pub usd: f64,
    /// Model → its cost, priced models only.
    pub by_model: BTreeMap<String, f64>,
    pub partial: bool,
}

/// A day summed over some of the tasks (`Store::sum_day`).
struct DaySum {
    tasks: u64,
    /// Seconds: the sum of the tasks' work, the part of it by `Crew::Own` tasks, and their union.
    work: i64,
    own_work: i64,
    busy: i64,
    /// (provider, model) → usage.
    by_model: BTreeMap<(String, String), Use>,
}

/// What is kept on disk, and what is in memory of it.
pub struct Store {
    dir: PathBuf,
    pub tasks: BTreeMap<String, Task>,
    /// Day → its summary row (without the cost's meaning, which follows the plans when sent).
    pub daily: BTreeMap<String, Value>,
    tasks_dirty: bool,
    daily_dirty: bool,
}

impl Store {
    /// Reads `tasks.jsonl` and `daily.jsonl` from `dir`, skipping lines it cannot read.
    pub fn load(dir: &Path) -> Store {
        let lines = |name: &str| -> Vec<Value> {
            std::fs::read_to_string(dir.join(name))
                .map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
                .unwrap_or_default()
        };
        let tasks = lines("tasks.jsonl")
            .into_iter()
            .filter_map(|v| serde_json::from_value::<Task>(v).ok())
            .map(|t| (t.id(), t))
            .collect();
        let daily = lines("daily.jsonl")
            .into_iter()
            .filter_map(|v| Some((v["date"].as_str()?.to_string(), v)))
            .collect();
        Store { dir: dir.to_path_buf(), tasks, daily, tasks_dirty: false, daily_dirty: false }
    }

    /// Takes an event in; returns the local day it counts on.
    pub fn apply(&mut self, ev: &Ev) -> String {
        let id = format!("{}:{}", ev.provider.id(), ev.session);
        let t = self.tasks.entry(id).or_insert_with(|| Task {
            provider: ev.provider.id().into(),
            session: ev.session.clone(),
            start: ev.at,
            last: ev.at,
            ..Default::default()
        });
        match ev.wake {
            Some(turn) => t.add_wake(turn, ev.at),
            None => t.add_time(ev.at),
        }
        let day = time::day(ev.at);
        if let Some((model, tokens)) = &ev.usage {
            let u = Use::of(model, tokens);
            if ev.sub {
                t.sub.add(&u);
            } else if t.model.as_ref().is_none_or(|(at, _)| ev.at >= *at) {
                t.model = Some((ev.at, model.clone()));
            }
            t.days.entry(day.clone()).or_default().entry(model.clone()).or_default().add(&u);
        }
        self.tasks_dirty = true;
        day
    }

    /// A session's title and directory, where it has none yet.
    pub fn meta(&mut self, p: Provider, session: &str, m: &Meta) {
        if let Some(t) = self.tasks.get_mut(&format!("{}:{session}", p.id())) {
            if t.title.is_none() && m.title.is_some() {
                t.title = m.title.clone();
                self.tasks_dirty = true;
            }
            if t.cwd.is_none() && m.cwd.is_some() {
                t.cwd = m.cwd.clone();
                self.tasks_dirty = true;
            }
        }
    }

    /// Names task `id` after the rapp terminal it runs in.
    pub fn label(&mut self, id: &str, label: &str) {
        if let Some(t) = self.tasks.get_mut(id) {
            if t.label.as_deref() != Some(label) {
                t.label = Some(label.to_string());
                self.tasks_dirty = true;
            }
        }
    }

    /// Records that task `id` runs in the rapp terminal `term`.
    pub fn ran_in(&mut self, id: &str, term: &str) {
        if let Some(t) = self.tasks.get_mut(id) {
            if t.ran_in.as_deref() != Some(term) {
                t.ran_in = Some(term.to_string());
                self.tasks_dirty = true;
            }
        }
    }

    /// Records task `id`'s team, unless it has one already.
    pub fn set_crew(&mut self, id: &str, crew: Crew) {
        if let Some(t) = self.tasks.get_mut(id).filter(|t| t.crew.is_none()) {
            t.crew = Some(crew);
            self.tasks_dirty = true;
        }
    }

    /// Marks the tasks run in the Host's directory `dir` that were last active before `before` (the ledger's
    /// start) as the Host's own, where they have no team yet. Returns how many it marked.
    pub fn mark_self(&mut self, dir: &Path, before: i64) -> usize {
        let mut n = 0;
        for t in self.tasks.values_mut() {
            if t.crew.is_none() && t.last < before && t.cwd.as_deref().is_some_and(|c| rapp_patrol::attend::same_dir(dir, c)) {
                t.crew = Some(Crew::Own);
                n += 1;
            }
        }
        self.tasks_dirty |= n > 0;
        n
    }

    /// Local day `d` summed over the tasks `keep` lets in; None when none of them touched it.
    fn sum_day(&self, d: &str, keep: impl Fn(&Task) -> bool) -> Option<DaySum> {
        let (a, b) = time::bounds(d)?;
        let (mut tasks, mut work, mut own_work) = (0u64, 0i64, 0i64);
        let mut spans = Vec::new();
        let mut by_model: BTreeMap<(String, String), Use> = BTreeMap::new();
        for t in self.tasks.values().filter(|t| keep(t)) {
            let w = t.work_in(a, b);
            let used = t.days.get(d);
            if w == 0 && used.is_none() {
                continue;
            }
            tasks += 1;
            work += w;
            if t.crew == Some(Crew::Own) {
                own_work += w;
            }
            spans.extend(t.spans().into_iter().filter(|(s, e)| *e > a && *s < b).map(|(s, e)| (s.max(a), e.min(b))));
            for (m, u) in used.into_iter().flatten() {
                by_model.entry((t.provider.clone(), m.clone())).or_default().add(u);
            }
        }
        if tasks == 0 {
            return None;
        }
        Some(DaySum { tasks, work, own_work, busy: union(&mut spans), by_model })
    }

    /// The Host's team on local day `d`: the tasks with a `crew`, summed as `row` sums all of them.
    pub fn crew_row(&self, d: &str) -> Option<CrewDay> {
        let s = self.sum_day(d, |t| t.crew.is_some())?;
        let mut total = Use::default();
        let mut by_model: BTreeMap<String, f64> = BTreeMap::new();
        for ((_, m), u) in &s.by_model {
            total.add(u);
            if !u.unpriced {
                *by_model.entry(m.clone()).or_default() += u.usd;
            }
        }
        by_model.values_mut().for_each(|v| *v = round2(*v));
        Some(CrewDay {
            work_min: (s.work / 60) as u64,
            busy_min: (s.busy / 60) as u64,
            self_min: (s.own_work / 60) as u64,
            tasks: s.tasks,
            tokens: total.tokens.main(),
            usd: round2(total.usd),
            by_model,
            partial: total.unpriced,
        })
    }

    /// The summary of local day `d` from the tasks (`{date, tasks, busy_min, work_min, tokens, by_model, by_provider}`).
    pub fn row(&self, d: &str) -> Option<Value> {
        let DaySum { tasks, work, busy, by_model, .. } = self.sum_day(d, |_| true)?;
        let mut total = Use::default();
        let mut by_provider: BTreeMap<&str, Use> = BTreeMap::new();
        for ((p, _), u) in &by_model {
            total.add(u);
            by_provider.entry(p).or_default().add(u);
        }
        Some(json!({
            "date": d, "tasks": tasks, "busy_min": busy / 60, "work_min": work / 60,
            "tokens": total.tokens.json(),
            "by_model": by_model.iter().map(|((p, m), u)| model_json(p, m, u, true)).collect::<Vec<_>>(),
            "by_provider": by_provider.iter().map(|(p, u)| (p.to_string(), json!({"usd": round2(u.usd), "unpriced": u.unpriced, "tokens": u.tokens.json()}))).collect::<serde_json::Map<_, _>>(),
            "priced_at": price::PRICED_AT,
        }))
    }

    /// Counts the days the tasks touch again (within the last 90 days), forgets what is past keeping, and returns
    /// today's row.
    pub fn settle(&mut self, now: i64) -> Option<Value> {
        let oldest_task = now - KEEP_TASK_DAYS * 86400;
        let before = self.tasks.len();
        self.tasks.retain(|_, t| t.last >= oldest_task);
        self.tasks_dirty |= self.tasks.len() != before;
        let floor = time::days_before(now, KEEP_TASK_DAYS - 1);
        let mut dates = BTreeSet::new();
        for t in self.tasks.values() {
            dates.extend(t.dates().into_iter().filter(|d| *d >= floor));
        }
        for d in dates {
            if let Some(row) = self.row(&d) {
                if self.daily.get(&d) != Some(&row) {
                    self.daily.insert(d, row);
                    self.daily_dirty = true;
                }
            }
        }
        let keep_from = time::days_before(now, KEEP_DAILY_DAYS);
        let before = self.daily.len();
        self.daily.retain(|d, _| *d >= keep_from);
        self.daily_dirty |= self.daily.len() != before;
        self.daily.get(&time::day(now)).cloned()
    }

    /// Writes what changed.
    pub fn save(&mut self) -> anyhow::Result<()> {
        if self.tasks_dirty {
            let text: String = self.tasks.values().filter_map(|t| serde_json::to_string(t).ok()).map(|l| l + "\n").collect();
            rapp_net::config::write_private(&self.dir.join("tasks.jsonl"), text.as_bytes())?;
            self.tasks_dirty = false;
        }
        if self.daily_dirty {
            let text: String = self.daily.values().map(|r| r.to_string() + "\n").collect();
            rapp_net::config::write_private(&self.dir.join("daily.jsonl"), text.as_bytes())?;
            self.daily_dirty = false;
        }
        Ok(())
    }

    /// Drops `p`'s tasks so they can be rebuilt from `p`'s logs (e.g. upgrading agy from `.db` mtimes to JSONL
    /// transcripts), returning each session's previously matched terminal bindings (`crew`, `label`, `ran_in`). Recent
    /// daily rows (within the 90-day task window) are cleared so `settle` sums them anew without stale shadow tasks.
    pub fn reset_provider(&mut self, p: Provider, now: i64) -> BTreeMap<String, KeptLink> {
        let pid = p.id();
        let mut kept = BTreeMap::new();
        let mut touched_dates = BTreeSet::new();
        let floor = time::days_before(now, KEEP_TASK_DAYS - 1);
        self.tasks.retain(|_, t| {
            if t.provider != pid {
                return true;
            }
            touched_dates.extend(t.dates().into_iter().filter(|d| *d >= floor));
            if !t.session.contains('@') && (t.crew.is_some() || t.label.is_some() || t.ran_in.is_some()) {
                kept.insert(t.session.clone(), (t.crew, t.label.clone(), t.ran_in.clone()));
            }
            self.tasks_dirty = true;
            false
        });
        for d in touched_dates {
            if self.daily.remove(&d).is_some() {
                self.daily_dirty = true;
            }
        }
        kept
    }

    /// Re-applies terminal bindings saved by `reset_provider` onto rebuilt tasks of `p`.
    pub fn restore_links(&mut self, p: Provider, kept: &BTreeMap<String, KeptLink>) {
        for (session, (crew, label, ran_in)) in kept {
            let id = format!("{}:{session}", p.id());
            if let Some(c) = crew {
                self.set_crew(&id, *c);
            }
            if let Some(l) = label {
                self.label(&id, l);
            }
            if let Some(r) = ran_in {
                self.ran_in(&id, r);
            }
        }
    }

    /// The tasks active within `[since, until)`, newest first.
    pub fn tasks_between(&self, since: i64, until: i64) -> Vec<&Task> {
        let mut v: Vec<&Task> = self.tasks.values().filter(|t| t.last >= since && t.start < until).collect();
        v.sort_by_key(|t| std::cmp::Reverse(t.last));
        v
    }
}

/// The length of the union of `spans` (sorted in place), in seconds.
pub fn union(spans: &mut [(i64, i64)]) -> i64 {
    spans.sort();
    let (mut total, mut cur): (i64, Option<(i64, i64)>) = (0, None);
    for &(s, e) in spans.iter() {
        match &mut cur {
            Some((_, ce)) if s <= *ce => *ce = (*ce).max(e),
            _ => {
                if let Some((cs, ce)) = cur {
                    total += ce - cs;
                }
                cur = Some((s, e));
            }
        }
    }
    if let Some((cs, ce)) = cur {
        total += ce - cs;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(p: Provider, s: &str, at: i64, usage: Option<(&str, Tokens)>) -> Ev {
        Ev { provider: p, session: s.into(), at, sub: false, usage: usage.map(|(m, t)| (m.to_string(), t)), wake: None }
    }

    fn noon() -> i64 {
        time::bounds(&time::day(time::now())).unwrap().0 + 12 * 3600
    }

    #[test]
    fn gaps_over_five_minutes_are_not_work() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t0 = noon();
        for at in [t0, t0 + 240, t0 + 540, t0 + 540 + 301] {
            s.apply(&ev(Provider::Claude, "a", at, None));
        }
        let t = &s.tasks["claude:a"];
        // [t0, t0+540] is one stretch (each gap ≤ 5 min, and exactly 5 min counts); the last event stands alone.
        assert_eq!(t.segs, vec![(t0, t0 + 540), (t0 + 841, t0 + 841)]);
        assert_eq!(t.work_in(i64::MIN / 2, i64::MAX / 2), 540 + 60);
    }

    fn wake(s: &str, turn: i64, at: i64) -> Ev {
        Ev { wake: Some(turn), ..ev(Provider::Agy, s, at, None) }
    }

    #[test]
    fn a_timer_s_turn_never_joins_other_work_and_counts_only_when_it_runs_on() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t0 = noon();
        // A person's turn, then ticks every 5 minutes (each 15 s) for two hours: the person's minute only.
        s.apply(&ev(Provider::Agy, "a", t0, None));
        for k in 1..=24 {
            let t = t0 + k * 300;
            s.apply(&wake("a", t, t));
            s.apply(&wake("a", t, t + 15));
        }
        let t = &s.tasks["agy:a"];
        assert_eq!(t.work_in(i64::MIN / 2, i64::MAX / 2), MIN_SEG);
        assert_eq!(t.segs, vec![(t0, t0)]);
        assert!(t.wakes.len() <= 2, "short looks long gone are not kept: {:?}", t.wakes);
        assert_eq!((t.start, t.last), (t0, t0 + 24 * 300 + 15));
        // A tick that runs on 3 minutes counts as it is, and does not join the person's minute 4 minutes after it.
        let t1 = t0 + 25 * 300;
        for k in 0..=6 {
            s.apply(&wake("a", t1, t1 + k * 30));
        }
        s.apply(&ev(Provider::Agy, "a", t1 + 180 + 240, None));
        // A step of the same turn after a long wait (its command came back) counts as a step of a person's turn would.
        s.apply(&wake("a", t1, t1 + 1000));
        let t = &s.tasks["agy:a"];
        assert_eq!(t.spans(), vec![(t0, t0 + 60), (t1, t1 + 180), (t1 + 420, t1 + 480), (t1 + 1000, t1 + 1060)]);
        assert_eq!(t.work_in(i64::MIN / 2, i64::MAX / 2), 60 + 180 + 60 + 60);
        // Kept and read back as it was; a task written before has no `wakes` and reads as before.
        s.save().unwrap();
        let back = Store::load(d.path());
        assert_eq!(back.tasks["agy:a"], s.tasks["agy:a"]);
        let old: Task = serde_json::from_value(json!({"provider":"claude","session":"o","start":t0,"last":t0 + 540,"segs":[[t0, t0 + 540]]})).unwrap();
        assert!(old.wakes.is_empty());
        assert_eq!(old.work_in(i64::MIN / 2, i64::MAX / 2), 540);
        assert!(!serde_json::to_string(&old).unwrap().contains("wakes"));
    }

    #[test]
    fn a_timer_s_turn_still_counts_when_later_events_came_first() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t0 = noon();
        // A subagent's file, read before the session's, already brought work an hour on.
        s.apply(&ev(Provider::Claude, "a", t0 + 3600, None));
        for k in 0..=6 {
            s.apply(&Ev { wake: Some(t0), ..ev(Provider::Claude, "a", t0 + k * 30, None) });
        }
        assert_eq!(s.tasks["claude:a"].spans(), vec![(t0, t0 + 180), (t0 + 3600, t0 + 3660)]);
    }

    #[test]
    fn busy_is_the_union_and_work_is_the_sum() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t0 = noon();
        for name in ["a", "b", "c"] {
            for i in 0..=12 {
                s.apply(&ev(Provider::Codex, name, t0 + i * 300, None));
            }
        }
        let row = s.row(&time::day(t0)).unwrap();
        assert_eq!((&row["tasks"], &row["busy_min"], &row["work_min"]), (&json!(3), &json!(60), &json!(180)), "{row}");
    }

    #[test]
    fn crew_row_counts_only_the_crew() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t0 = noon();
        let mt = Tokens { input: 1_000_000, output: 1_000_000, ..Default::default() };
        for (name, model) in [("a", "mystery-model"), ("b", "claude-opus-5-5"), ("c", "claude-opus-5-5")] {
            for i in 0..=12 {
                s.apply(&ev(Provider::Codex, name, t0 + i * 300, None));
            }
            s.apply(&ev(Provider::Codex, name, t0, Some((model, mt))));
        }
        let day = time::day(t0);
        assert!(s.crew_row(&day).is_none(), "no crew yet");
        s.set_crew("codex:a", Crew::Own);
        s.set_crew("codex:b", Crew::Child);
        s.set_crew("codex:b", Crew::Own);
        assert_eq!(s.tasks["codex:b"].crew, Some(Crew::Child), "set once");
        let c = s.crew_row(&day).unwrap();
        assert_eq!((c.tasks, c.work_min, c.busy_min, c.self_min), (2, 120, 60, 60), "{c:?}");
        assert_eq!(c.tokens, 4_000_000);
        assert_eq!(c.usd, 24.0);
        assert_eq!(c.by_model, BTreeMap::from([("claude-opus-5-5".to_string(), 24.0)]));
        assert!(c.partial);
        // The device's row still counts everyone.
        assert_eq!(s.row(&day).unwrap()["tasks"], 3);
    }

    #[test]
    fn mark_self_only_before_the_ledger() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let before = noon();
        for (name, cwd, at) in [("p", "/h/", before - 100), ("q", "/h", before + 100), ("r", "/h", before - 100), ("x", "/x", before - 100)] {
            s.apply(&ev(Provider::Claude, name, at, None));
            s.meta(Provider::Claude, name, &Meta { title: None, cwd: Some(cwd.into()) });
        }
        s.set_crew("claude:r", Crew::Child);
        assert_eq!(s.mark_self(Path::new("/h"), before), 1);
        let crew = |n: &str| s.tasks[&format!("claude:{n}")].crew;
        assert_eq!((crew("p"), crew("q"), crew("r"), crew("x")), (Some(Crew::Own), None, Some(Crew::Child), None));
    }

    #[test]
    fn a_stretch_across_midnight_is_split() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let (_, midnight) = time::bounds(&time::day(noon())).unwrap();
        for i in -6..=6 {
            s.apply(&ev(Provider::Claude, "a", midnight + i * 120, None));
        }
        let before = s.row(&time::day(midnight - 1)).unwrap();
        let after = s.row(&time::day(midnight)).unwrap();
        assert_eq!((&before["work_min"], &after["work_min"]), (&json!(12), &json!(12)));
        // 忙碌 is split at midnight the same way (SF-261213-27).
        assert_eq!((&before["busy_min"], &after["busy_min"]), (&json!(12), &json!(12)));
    }

    #[test]
    fn a_task_still_running_counts_to_its_latest_event() {
        // SF-261213-27: no time is made up between the last event and now; the next event within 5 minutes joins on.
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t0 = noon();
        s.apply(&ev(Provider::Claude, "a", t0, None));
        s.apply(&ev(Provider::Claude, "a", t0 + 240, None));
        let today = s.settle(t0 + 3600).unwrap();
        assert_eq!((&today["work_min"], &today["busy_min"]), (&json!(4), &json!(4)));
        s.apply(&ev(Provider::Claude, "a", t0 + 480, None));
        let today = s.settle(t0 + 3600).unwrap();
        assert_eq!((&today["work_min"], &today["busy_min"]), (&json!(8), &json!(8)));
    }

    #[test]
    fn usage_is_priced_as_it_comes_in() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t = Tokens { input: 1_000_000, output: 1_000_000, ..Default::default() };
        s.apply(&ev(Provider::Claude, "a", noon(), Some(("claude-opus-5-5", t))));
        s.apply(&ev(Provider::Claude, "a", noon() + 10, Some(("mystery-model", t))));
        let row = s.row(&time::day(noon())).unwrap();
        assert_eq!(row["by_provider"]["claude"]["usd"], 24.0, "{row}");
        assert_eq!(row["by_provider"]["claude"]["unpriced"], true);
        let task = s.tasks["claude:a"].json(true);
        assert_eq!(task["cost"], 24.0);
        assert_eq!(task["by_model"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn the_model_is_the_latest_own_one() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t = |n| Tokens { output: n, ..Default::default() };
        // Mostly Opus, then a switch to Sonnet in the same session; a subtask on Haiku after it does not count.
        s.apply(&ev(Provider::Claude, "a", noon(), Some(("claude-opus-5-5", t(9000)))));
        s.apply(&ev(Provider::Claude, "a", noon() + 20, Some(("claude-sonnet-5-5", t(10)))));
        let mut sub = ev(Provider::Claude, "a", noon() + 30, Some(("claude-haiku-5-5", t(10))));
        sub.sub = true;
        s.apply(&sub);
        // One read late, from before the switch, changes nothing.
        s.apply(&ev(Provider::Claude, "a", noon() + 10, Some(("claude-opus-5-5", t(10)))));
        s.apply(&ev(Provider::Claude, "a", noon() + 40, None));
        assert_eq!(s.tasks["claude:a"].json(true)["model"], "claude-sonnet-5-5");
        s.save().unwrap();
        assert_eq!(Store::load(d.path()).tasks["claude:a"].json(true)["model"], "claude-sonnet-5-5");
        // A task with no usage of its own says none.
        s.apply(&ev(Provider::Claude, "b", noon(), None));
        assert!(s.tasks["claude:b"].json(true).get("model").is_none());
    }

    #[test]
    fn it_survives_a_reload_and_keeps_old_days() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        s.apply(&ev(Provider::Claude, "a", noon(), Some(("claude-opus-5-5", Tokens { output: 10, ..Default::default() }))));
        s.meta(Provider::Claude, "a", &Meta { title: Some("修 bug".into()), cwd: Some("/x/rapp".into()) });
        let today = s.settle(time::now()).unwrap();
        assert_eq!(today["tasks"], 1);
        // A day long gone (its tasks dropped after 90 days) stays as it was summed up.
        s.daily.insert("2025-01-01".into(), json!({"date":"2025-01-01","tasks":9}));
        s.daily_dirty = true;
        s.save().unwrap();
        let again = Store::load(d.path());
        assert_eq!(again.tasks["claude:a"].title.as_deref(), Some("修 bug"));
        assert_eq!(again.tasks["claude:a"].json(true)["project"], "rapp");
        assert_eq!(again.daily["2025-01-01"]["tasks"], 9);
    }

    #[test]
    fn old_tasks_and_rows_are_dropped() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let now = time::now();
        s.apply(&ev(Provider::Claude, "old", now - 91 * 86400, None));
        s.daily.insert(time::days_before(now, 731), json!({}));
        s.settle(now);
        assert!(s.tasks.is_empty());
        assert!(!s.daily.contains_key(&time::days_before(now, 731)));
    }

    #[test]
    fn round2_normalises_negative_zero_and_reset_keeps_links() {
        assert!(!round2(-0.0).is_sign_negative());
        assert_eq!(serde_json::to_string(&round2(-0.0)).unwrap(), "0.0");

        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path());
        let t0 = noon();
        s.apply(&ev(Provider::Agy, "conv-1", t0, None));
        s.apply(&ev(Provider::Agy, "/w@2026-12-17", t0, None));
        s.apply(&ev(Provider::Claude, "c-1", t0, Some(("claude-opus-5-5", Tokens { output: 50, ..Default::default() }))));
        s.set_crew("agy:conv-1", Crew::Own);
        s.label("agy:conv-1", "高桥·健二");
        s.ran_in("agy:conv-1", "term:pty:1797406179T00");
        s.settle(t0);
        let kept = s.reset_provider(Provider::Agy, t0);
        assert_eq!(kept.len(), 1);
        assert!(!s.tasks.contains_key("agy:/w@2026-12-17"));
        assert!(s.tasks.contains_key("claude:c-1"));
        s.apply(&ev(Provider::Agy, "conv-1", t0, Some(("gemini-4-carbon-high", Tokens { input: 1000, output: 500, ..Default::default() }))));
        s.restore_links(Provider::Agy, &kept);
        let rebuilt = &s.tasks["agy:conv-1"];
        assert_eq!((rebuilt.crew, rebuilt.label.as_deref(), rebuilt.ran_in.as_deref()), (Some(Crew::Own), Some("高桥·健二"), Some("term:pty:1797406179T00")));
    }

    #[test]
    fn union_of_spans() {
        assert_eq!(union(&mut [(0, 10), (5, 15), (20, 30)]), 25);
        assert_eq!(union(&mut []), 0);
    }
}
