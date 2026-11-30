//! `daemon.log`: plain timestamped lines. Never request bodies beyond the cmd name, never args.
//! Capped at [`LOG_MAX`] (the old text moves to `daemon.log.1`); never written through a symlink;
//! lines any local user can cause ([`Log::noisy`]) at most once per [`NOISY_EVERY`] per kind.

use crate::logfile::{rotate_if_over, LOG_MAX};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One line per kind of noisy event in this window; the rest are counted.
pub const NOISY_EVERY: Duration = Duration::from_secs(10);

pub struct Log {
    path: PathBuf,
    max: u64,
    /// The open file and how many bytes it holds.
    file: Mutex<Option<(std::fs::File, u64)>>,
    /// Per kind: when a line was last written, and how many were dropped since.
    noisy: Mutex<HashMap<&'static str, (Instant, u64)>>,
}

impl Log {
    pub fn new(dir: &Path) -> Log {
        Log::with_max(dir, LOG_MAX)
    }

    fn with_max(dir: &Path, max: u64) -> Log {
        let path = dir.join("daemon.log");
        rotate_if_over(&path, max);
        Log {
            path,
            max,
            file: Mutex::new(None),
            noisy: Mutex::new(HashMap::new()),
        }
    }

    pub fn line(&self, msg: &str) {
        use std::os::unix::fs::OpenOptionsExt;
        let mut slot = self.file.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            if let Some(dir) = self.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            *slot = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&self.path)
                .ok()
                .and_then(|f| {
                    let len = f.metadata().ok().filter(|m| m.is_file())?.len();
                    Some((f, len))
                });
        }
        let text = format!("{} {msg}\n", stamp());
        let Some((f, len)) = slot.as_mut() else {
            return;
        };
        if f.write_all(text.as_bytes()).is_err() {
            *slot = None; // reopen next time (dir removed)
            return;
        }
        *len += text.len() as u64;
        if *len > self.max {
            *slot = None;
            rotate_if_over(&self.path, self.max);
        }
    }

    /// A line any local user can trigger at will (bad requests, refusals, connection floods):
    /// written at most once per [`NOISY_EVERY`] for each `kind`, with a count of the dropped ones.
    pub fn noisy(&self, kind: &'static str, msg: &str) {
        self.noisy_at(kind, msg, Instant::now());
    }

    fn noisy_at(&self, kind: &'static str, msg: &str, now: Instant) {
        let dropped = {
            let mut m = self.noisy.lock().unwrap_or_else(|e| e.into_inner());
            match m.get_mut(kind) {
                Some((last, n)) if now.saturating_duration_since(*last) < NOISY_EVERY => {
                    *n += 1;
                    return;
                }
                Some((last, n)) => {
                    *last = now;
                    std::mem::take(n)
                }
                None => {
                    m.insert(kind, (now, 0));
                    0
                }
            }
        };
        if dropped == 0 {
            self.line(msg);
        } else {
            self.line(&format!("{msg} ({dropped} more like it not logged)"));
        }
    }
}

/// Local time, `YYYY-MM-DD HH:MM:SS.mmm`.
fn stamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let t = now.as_secs() as libc::time_t;
    // SAFETY: tm is plain data; all-zero is a valid initial value.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: t and tm are valid for the call; localtime_r is the reentrant variant.
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return now.as_secs().to_string();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        now.subsec_millis()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_stamped_and_appended() {
        let d = tempfile::tempdir().unwrap();
        let log = Log::new(&d.path().join("logs"));
        log.line("one");
        log.line("two");
        let text = std::fs::read_to_string(d.path().join("logs/daemon.log")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" one") && lines[1].ends_with(" two"));
        assert_eq!(lines[0].as_bytes()[4], b'-');
        assert_eq!(lines[0].as_bytes()[10], b' ');
    }

    #[test]
    fn big_log_is_rotated_at_start() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("daemon.log");
        std::fs::write(d.path().join("daemon.log.1"), "older").unwrap();
        std::fs::File::create(&p).unwrap().set_len(5 * 1024 * 1024 + 1).unwrap();
        let log = Log::new(d.path());
        log.line("fresh");
        assert!(std::fs::read_to_string(&p).unwrap().ends_with(" fresh\n"));
        assert!(std::fs::metadata(&p).unwrap().len() < 100);
        assert_eq!(std::fs::metadata(d.path().join("daemon.log.1")).unwrap().len(), 5 * 1024 * 1024 + 1);
    }

    #[test]
    fn log_is_not_written_through_a_symlink() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("elsewhere");
        std::fs::write(&target, "keep").unwrap();
        std::os::unix::fs::symlink(&target, d.path().join("daemon.log")).unwrap();
        Log::new(d.path()).line("x");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
    }

    #[test]
    fn log_is_rotated_while_running() {
        let d = tempfile::tempdir().unwrap();
        let log = Log::with_max(d.path(), 100);
        for i in 0..10 {
            log.line(&format!("line {i}"));
        }
        let cur = std::fs::metadata(d.path().join("daemon.log")).unwrap().len();
        let old = std::fs::metadata(d.path().join("daemon.log.1")).unwrap().len();
        assert!(cur <= 100 + 40, "{cur}");
        assert!(old > 100, "{old}");
    }

    #[test]
    fn noisy_lines_are_collapsed() {
        let d = tempfile::tempdir().unwrap();
        let log = Log::new(d.path());
        let t0 = Instant::now();
        log.noisy_at("bad", "bad request from uid 1", t0);
        log.noisy_at("bad", "bad request from uid 2", t0 + Duration::from_secs(1));
        log.noisy_at("bad", "bad request from uid 3", t0 + Duration::from_secs(9));
        log.noisy_at("denied", "denied status from uid 4", t0 + Duration::from_secs(9));
        log.noisy_at("bad", "bad request from uid 5", t0 + Duration::from_secs(11));
        log.noisy_at("bad", "bad request from uid 6", t0 + Duration::from_secs(30));
        let text = std::fs::read_to_string(d.path().join("daemon.log")).unwrap();
        let lines: Vec<&str> = text.lines().map(|l| l.split_once(' ').unwrap().1.split_once(' ').unwrap().1).collect();
        assert_eq!(
            lines,
            [
                "bad request from uid 1",
                "denied status from uid 4",
                "bad request from uid 5 (2 more like it not logged)",
                "bad request from uid 6",
            ]
        );
    }
}
