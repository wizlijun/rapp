//! The Host's attendance (spec 2026-12-10-rapp-host-profile-p1 §4.4): the heartbeat in `.rapp-host/beat` and the
//! judging of when the Host was not there. Pure logic over integer Unix seconds: the caller passes `now`, so the
//! tests need no clock. A gap is only inferred after more than three beats have been missed.

use crate::ledger::{self, Back, Gap, Why};
use crate::store::{write_atomic, Store};
use chrono::{Local, TimeZone};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

fn beat_path(dir: &Path) -> PathBuf {
    Store::of(dir).root.join(ledger::BEAT)
}

/// The local date `YYYY-MM-DD` of a Unix time.
fn local_day(t: u64) -> String {
    Local.timestamp_opt(t as i64, 0).earliest().map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// What the heartbeat file says.
struct Beat {
    /// When it was last touched: the heartbeat.
    at: u64,
    /// The day and the seconds up on that day.
    day: String,
    up_s: u64,
    /// The component was switched off after this heartbeat (`mark_off`).
    off: bool,
}

fn read_beat(dir: &Path) -> Option<(Beat, serde_json::Value)> {
    let p = beat_path(dir);
    let at = std::fs::metadata(&p).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let v: serde_json::Value = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let day = v.get("day").and_then(|d| d.as_str()).unwrap_or("").to_string();
    let up_s = v.get("up_s").and_then(|u| u.as_u64()).unwrap_or(0);
    let off = v.get("off") == Some(&serde_json::Value::Bool(true));
    Some((Beat { at, day, up_s, off }, v))
}

/// Writes the heartbeat file with `body`, its modification time (the heartbeat) set to `at`.
fn put_beat(dir: &Path, body: &serde_json::Value, at: u64) -> Result<(), String> {
    let p = beat_path(dir);
    write_atomic(&p, body.to_string().as_bytes())?;
    let f = std::fs::OpenOptions::new().write(true).open(&p).map_err(|e| format!("写不了 {}：{e}", p.display()))?;
    f.set_modified(UNIX_EPOCH + Duration::from_secs(at)).map_err(|e| format!("写不了 {}：{e}", p.display()))
}

/// The Host component was switched off (not stopped with the service, nor started again with new settings): the
/// heartbeat file says so, keeping its heartbeat, so that the next run books the stretch since as `off` even when the
/// service started again in between. Nothing to do before the first heartbeat.
pub fn mark_off(dir: &Path) -> Result<(), String> {
    let Some((b, mut v)) = read_beat(dir) else { return Ok(()) };
    if b.off {
        return Ok(());
    }
    if !v.is_object() {
        v = serde_json::json!({ "day": b.day, "up_s": b.up_s });
    }
    v["off"] = serde_json::Value::Bool(true);
    put_beat(dir, &v, b.at)
}

/// The Host's attendance within one run of the Host component.
pub struct Attend {
    /// Seconds in a minute: the heartbeat is one of these, a gap is three.
    minute: u64,
    /// The last heartbeat written, or found at the start.
    beat_at: Option<u64>,
    /// Where the next gap begins: the last heartbeat, or the end of a sleep.
    anchor: Option<u64>,
    /// When the Host was last looked at in this run.
    last_look: Option<u64>,
    /// When it was last looked at and there, with no break since.
    last_present: Option<u64>,
    /// No look yet in this run.
    first_look: bool,
    day: String,
    up_s: u64,
    /// `up_s` as the beat file holds it.
    up_s_saved: u64,
    /// The day before `day`, as far as this run knows it.
    prev: Option<(String, u64)>,
}

impl Attend {
    fn beat(&self) -> u64 {
        self.minute
    }

    fn gap(&self) -> u64 {
        3 * self.minute
    }

    /// Start of a run of the component: a long silence since the last heartbeat is a gap, from that heartbeat: `off`
    /// when the component was switched off after it (`mark_off`, taken back here), else `service` when the service
    /// came up after it (`svc_started`), else `off`.
    pub fn start(dir: &Path, minute: u64, svc_started: u64, now: u64) -> Attend {
        let read = read_beat(dir);
        let switched_off = read.as_ref().is_some_and(|(b, _)| b.off);
        if let Some((b, v)) = read.as_ref().filter(|(b, _)| b.off) {
            let mut v = v.clone();
            if let Some(o) = v.as_object_mut() {
                o.remove("off");
            }
            // Left in place, the next run would take a service stop for the switch.
            let _ = put_beat(dir, &v, b.at);
        }
        let beat = read.map(|(b, _)| (b.at, b.day, b.up_s));
        let a = Attend {
            minute,
            beat_at: beat.as_ref().map(|b| b.0),
            anchor: beat.as_ref().map(|b| b.0),
            last_look: None,
            last_present: None,
            first_look: true,
            day: beat.as_ref().map(|b| b.1.clone()).unwrap_or_default(),
            up_s: beat.as_ref().map(|b| b.2).unwrap_or(0),
            up_s_saved: beat.as_ref().map(|b| b.2).unwrap_or(0),
            prev: None,
        };
        if let Some((at, _, _)) = beat {
            let last_done = ledger::gaps(dir).last().map(|g| g.to.is_some()).unwrap_or(true);
            if now.saturating_sub(at) > a.gap() && last_done {
                let why = if !switched_off && svc_started > at { Why::Service } else { Why::Off };
                // A failed write leaves the gap unrecorded; it is only an inference anyway.
                let _ = ledger::open_gap(dir, &Gap { from: at, to: None, why, back: None });
            }
        }
        a
    }

    fn open_now(dir: &Path) -> bool {
        ledger::gaps(dir).last().map(|g| g.to.is_none()).unwrap_or(false)
    }

    /// One look at the Host. `present`: the harness is running; `held_off`: the start check did not pass.
    pub fn look(&mut self, dir: &Path, now: u64, present: bool, held_off: bool) -> Result<(), String> {
        let today = local_day(now);
        if self.day != today {
            let old = std::mem::replace(&mut self.day, today.clone());
            let up = std::mem::take(&mut self.up_s);
            if !old.is_empty() {
                self.prev = Some((old, up));
            }
        }
        // Slept or stopped inside this run: the stretch since the last look is the service's.
        if let Some(l) = self.last_look {
            if now.saturating_sub(l) > self.gap() {
                // A gap open before the sleep ended when the Host was last seen: the night is the service's.
                // It has no better way back than `rapp`; the Host component did not bring it back.
                if Self::open_now(dir) {
                    ledger::close_gap(dir, l, Back::Rapp)?;
                }
                ledger::open_gap(dir, &Gap { from: l, to: Some(now), why: Why::Service, back: Some(Back::Start) })?;
                self.anchor = Some(now);
                self.last_present = None;
            }
        }
        let first = self.first_look;
        self.first_look = false;
        self.last_look = Some(now);
        if present {
            if Self::open_now(dir) {
                ledger::close_gap(dir, now, if first { Back::Start } else { Back::Rapp })?;
            }
            if let Some(p) = self.last_present {
                self.up_s += now.saturating_sub(p).min(2 * self.beat());
            }
            self.last_present = Some(now);
            if self.beat_at.map(|b| now.saturating_sub(b) >= self.beat()).unwrap_or(true) {
                self.write_beat(dir, now)?;
            }
        } else {
            self.last_present = None;
            if !Self::open_now(dir) {
                let from = self.anchor.unwrap_or(now);
                let why = if held_off { Why::Off } else { Why::Term };
                ledger::open_gap(dir, &Gap { from, to: None, why, back: None })?;
            }
        }
        Ok(())
    }

    /// Write the heartbeat file; its modification time is set to `now`, which is the heartbeat.
    fn write_beat(&mut self, dir: &Path, now: u64) -> Result<(), String> {
        put_beat(dir, &serde_json::json!({ "day": self.day, "up_s": self.up_s }), now)?;
        self.beat_at = Some(now);
        self.anchor = Some(now);
        self.up_s_saved = self.up_s;
        Ok(())
    }

    /// Seconds in one of its minutes.
    pub fn minute(&self) -> u64 {
        self.minute
    }

    /// Minutes the Host was there on `day`; known for today and yesterday only.
    pub fn up_min(&self, day: &str) -> Option<u64> {
        let s = if self.day == day {
            self.up_s
        } else {
            self.prev.as_ref().filter(|p| p.0 == day).map(|p| p.1)?
        };
        Some(s / self.minute)
    }
}

/// Whether the task directory `a` is the Host directory `b`: a trailing separator does not matter, and on
/// Windows neither do case and the kind of slash.
pub fn same_dir(a: &Path, b: &str) -> bool {
    fn norm(s: &str) -> String {
        let s = if cfg!(windows) { s.replace('\\', "/").to_lowercase() } else { s.to_string() };
        let t = s.trim_end_matches('/');
        if t.is_empty() && !s.is_empty() { "/".to_string() } else { t.to_string() }
    }
    norm(&a.to_string_lossy()) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    const M: u64 = 60;

    fn set_beat(dir: &Path, at: u64) {
        let p = beat_path(dir);
        write_atomic(&p, br#"{"day":"1970-01-01","up_s":0}"#).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
    }

    /// Noon of the local day today, so a few minutes of fake time stay in one day.
    fn noon() -> u64 {
        ledger::day_start(chrono::Local::now().date_naive()) + 12 * 3600
    }

    #[test]
    fn short_service_restart_is_not_a_gap() {
        let t = tempfile::tempdir().unwrap();
        set_beat(t.path(), 100);
        Attend::start(t.path(), M, 150, 160);
        assert!(ledger::gaps(t.path()).is_empty());
    }

    #[test]
    fn long_service_stop_is_service() {
        let t = tempfile::tempdir().unwrap();
        set_beat(t.path(), 100);
        let mut a = Attend::start(t.path(), M, 400, 410);
        let g = ledger::gaps(t.path());
        assert_eq!(g, vec![Gap { from: 100, to: None, why: Why::Service, back: None }]);
        a.look(t.path(), 420, true, false).unwrap();
        let g = ledger::gaps(t.path());
        assert_eq!(g, vec![Gap { from: 100, to: Some(420), why: Why::Service, back: Some(Back::Start) }]);
    }

    #[test]
    fn open_gap_is_continued_not_doubled() {
        let t = tempfile::tempdir().unwrap();
        set_beat(t.path(), 100);
        Attend::start(t.path(), M, 400, 410);
        Attend::start(t.path(), M, 500, 520);
        assert_eq!(ledger::gaps(t.path()).len(), 1);
    }

    #[test]
    fn first_run_records_nothing() {
        let t = tempfile::tempdir().unwrap();
        Attend::start(t.path(), M, 10, 20);
        assert!(ledger::gaps(t.path()).is_empty());
    }

    #[test]
    fn component_off_is_off() {
        let t = tempfile::tempdir().unwrap();
        set_beat(t.path(), 100);
        Attend::start(t.path(), M, 50, 400);
        assert_eq!(ledger::gaps(t.path())[0].why, Why::Off);
    }

    #[test]
    fn switched_off_across_a_service_restart_is_off() {
        let t = tempfile::tempdir().unwrap();
        set_beat(t.path(), 100);
        mark_off(t.path()).unwrap();
        let (b, _) = read_beat(t.path()).unwrap();
        assert_eq!((b.at, b.off), (100, true), "the heartbeat is kept");
        Attend::start(t.path(), M, 400, 410);
        assert_eq!(ledger::gaps(t.path()), vec![Gap { from: 100, to: None, why: Why::Off, back: None }]);
        let (b, _) = read_beat(t.path()).unwrap();
        assert_eq!((b.at, b.off), (100, false), "taken back at the start");
        // A later stop of the service is the service's again.
        let u = tempfile::tempdir().unwrap();
        set_beat(u.path(), 100);
        mark_off(u.path()).unwrap();
        Attend::start(u.path(), M, 120, 130);
        assert!(ledger::gaps(u.path()).is_empty(), "switched on again soon");
        Attend::start(u.path(), M, 400, 410);
        assert_eq!(ledger::gaps(u.path())[0].why, Why::Service);
    }

    #[test]
    fn mark_off_before_any_beat_does_nothing() {
        let t = tempfile::tempdir().unwrap();
        mark_off(t.path()).unwrap();
        assert!(read_beat(t.path()).is_none());
    }

    #[test]
    fn harness_exit_is_term_back_rapp() {
        let t = tempfile::tempdir().unwrap();
        let n = noon();
        let mut a = Attend::start(t.path(), M, n, n);
        a.look(t.path(), n, true, false).unwrap();
        a.look(t.path(), n + 30, true, false).unwrap();
        a.look(t.path(), n + 60, false, false).unwrap();
        let g = ledger::gaps(t.path());
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].why, g[0].to), (Why::Term, None));
        // The last heartbeat was written at the first look; the one 30 s later was too soon for another.
        assert_eq!(g[0].from, n);
        a.look(t.path(), n + 90, true, false).unwrap();
        let g = ledger::gaps(t.path());
        assert_eq!((g[0].to, g[0].back), (Some(n + 90), Some(Back::Rapp)));
    }

    #[test]
    fn sleep_with_a_term_gap_open_is_service() {
        let t = tempfile::tempdir().unwrap();
        let n = noon();
        let mut a = Attend::start(t.path(), M, n, n);
        a.look(t.path(), n, true, false).unwrap();
        a.look(t.path(), n + 30, false, false).unwrap();
        a.look(t.path(), n + 60, false, false).unwrap();
        a.look(t.path(), n + 1000, false, false).unwrap();
        a.look(t.path(), n + 1030, true, false).unwrap();
        let g = ledger::gaps(t.path());
        assert_eq!(
            g,
            vec![
                Gap { from: n, to: Some(n + 60), why: Why::Term, back: Some(Back::Rapp) },
                Gap { from: n + 60, to: Some(n + 1000), why: Why::Service, back: Some(Back::Start) },
                Gap { from: n + 1000, to: Some(n + 1030), why: Why::Term, back: Some(Back::Rapp) },
            ]
        );
    }

    #[test]
    fn gap_after_a_sleep_starts_at_the_wake() {
        let t = tempfile::tempdir().unwrap();
        let n = noon();
        let mut a = Attend::start(t.path(), M, n, n);
        a.look(t.path(), n, true, false).unwrap();
        a.look(t.path(), n + 1000, false, true).unwrap();
        let g = ledger::gaps(t.path());
        assert_eq!(g.len(), 2);
        assert_eq!((g[0].from, g[0].to), (n, Some(n + 1000)));
        assert_eq!((g[1].from, g[1].why, g[1].to), (n + 1000, Why::Off, None));
    }

    #[test]
    fn allow_all_is_off() {
        let t = tempfile::tempdir().unwrap();
        let n = noon();
        let mut a = Attend::start(t.path(), M, n, n);
        a.look(t.path(), n, false, true).unwrap();
        let g = ledger::gaps(t.path());
        assert_eq!((g[0].why, g[0].from), (Why::Off, n));
    }

    #[test]
    fn sleep_inside_a_run_is_service() {
        let t = tempfile::tempdir().unwrap();
        let mut a = Attend::start(t.path(), M, 0, 90);
        a.look(t.path(), 100, true, false).unwrap();
        a.look(t.path(), 1000, true, false).unwrap();
        let g = ledger::gaps(t.path());
        assert_eq!(g, vec![Gap { from: 100, to: Some(1000), why: Why::Service, back: Some(Back::Start) }]);
    }

    #[test]
    fn up_counts_present_time() {
        let t = tempfile::tempdir().unwrap();
        let n = noon();
        let mut a = Attend::start(t.path(), M, n, n);
        for i in 0..10 {
            a.look(t.path(), n + 30 * i, true, false).unwrap();
        }
        assert_eq!(a.up_min(&local_day(n)), Some(4));
        assert_eq!(a.up_min("1999-01-01"), None);
    }

    #[test]
    fn up_survives_restart_same_day() {
        let t = tempfile::tempdir().unwrap();
        let n = noon();
        let mut a = Attend::start(t.path(), M, n, n);
        for i in 0..5 {
            a.look(t.path(), n + 30 * i, true, false).unwrap();
        }
        // The beat on disk holds what was counted when it was last written.
        let saved = a.up_s_saved;
        assert!(saved > 0);
        let mut b = Attend::start(t.path(), M, n + 200, n + 200);
        assert_eq!(b.up_s, saved);
        b.look(t.path(), n + 200, true, false).unwrap();
        b.look(t.path(), n + 230, true, false).unwrap();
        assert_eq!(b.up_s, saved + 30);
    }

    #[test]
    fn same_dir_ignores_trailing_separator_and_case_on_windows() {
        assert!(same_dir(Path::new("/h/agent/5/"), "/h/agent/5"));
        assert!(same_dir(Path::new("/h/agent/5"), "/h/agent/5/"));
        assert!(!same_dir(Path::new("/h/agent/5"), "/h/agent/6"));
        if cfg!(windows) {
            assert!(same_dir(Path::new("C:\\H"), "c:\\h"));
        } else {
            assert!(!same_dir(Path::new("/H"), "/h"));
        }
    }
}
