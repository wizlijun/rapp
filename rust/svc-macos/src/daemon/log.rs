//! `daemon.log`: plain timestamped lines. Never request bodies beyond the cmd name, never args.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Log {
    path: PathBuf,
    file: Mutex<Option<std::fs::File>>,
}

impl Log {
    pub fn new(dir: &Path) -> Log {
        Log {
            path: dir.join("daemon.log"),
            file: Mutex::new(None),
        }
    }

    pub fn line(&self, msg: &str) {
        let mut slot = self.file.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            if let Some(dir) = self.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            *slot = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .ok();
        }
        if let Some(f) = slot.as_mut() {
            if f.write_all(format!("{} {msg}\n", stamp()).as_bytes())
                .is_err()
            {
                *slot = None; // reopen next time (log rotated or dir removed)
            }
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
}
