//! Backups (reliability step 1 spec §9, `api/backup.md`): which builtin is in which tier, the
//! stream of a tier's files (`GET /v1/backup`), and the copies devices say they hold
//! (`POST /v1/backup/held`, in `GET /v1/health`).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use hyper::body::Bytes;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use crate::web::is_name;
use crate::{disk, Log};

/// Where a builtin's data goes in a backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    /// Not backed up: the state queue, which each device's outbox rebuilds.
    Skip,
    /// On every computer by default: settings, names, rules, the directory.
    Light,
    /// Private: only where the owner turned it on (and on the center's own device).
    Full,
}

/// Which builtin is in which tier. A builtin not here is [`Tier::Full`]: new things are taken
/// as private until they are listed as light (spec §9.1).
pub(crate) const TIERS: &[(&str, Tier)] = &[
    ("state", Tier::Skip),
    ("prefs", Tier::Light),
    ("devices", Tier::Light),
    ("rules", Tier::Light),
    ("who", Tier::Light),
    ("inputs", Tier::Full),
    ("pins", Tier::Full),
    ("gather", Tier::Full),
    ("pos", Tier::Full),
];

pub(crate) fn tier_of(name: &str) -> Tier {
    TIERS.iter().find(|(n, _)| *n == name).map_or(Tier::Full, |(_, t)| *t)
}

/// The tier asked for. `Full` holds the light one too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    Light,
    Full,
}

impl Want {
    pub(crate) fn parse(s: &str) -> Option<Want> {
        match s {
            "light" => Some(Want::Light),
            "full" => Some(Want::Full),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Want::Light => "light",
            Want::Full => "full",
        }
    }

    /// Whether a builtin of tier `t` is in this one.
    pub(crate) fn has(self, t: Tier) -> bool {
        match t {
            Tier::Skip => false,
            Tier::Light => true,
            Tier::Full => self == Want::Full,
        }
    }
}

/// A file a backup leaves out: one half written, or one moved aside because it could not be read.
fn left_out(name: &str) -> bool {
    name.ends_with(".tmp") || name.ends_with(".bad")
}

/// Every regular file at or under `<data>/<rel>`, as paths relative to `data` with `/`, sorted.
pub(crate) fn files_of(data: &Path, rel: &str) -> Vec<String> {
    let mut out = Vec::new();
    walk(data, rel, &mut out);
    out.sort();
    out
}

fn walk(data: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(m) = fs::symlink_metadata(data.join(rel)) else { return };
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if m.is_file() {
        if !left_out(name) {
            out.push(rel.to_string());
        }
        return;
    }
    if !m.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(data.join(rel)) else { return };
    for e in rd.flatten() {
        if let Ok(n) = e.file_name().into_string() {
            walk(data, &format!("{rel}/{n}"), out);
        }
    }
}

/// A file as it goes into a backup: an append-only `.ndjson` cut after its last full line.
/// None: it is gone (a month dropped meanwhile, say).
pub(crate) fn read_whole(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut b = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if path.extension().is_some_and(|x| x == "ndjson") {
        let keep = b.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
        b.truncate(keep);
    }
    Ok(Some(b))
}

/// Sends the stream: the first line, each file (`{"path","bytes"}`, its bytes, a newline), then
/// the end line with the count and the sha256 of every byte before it. Each file is read when its turn
/// comes. Ends early when the reader is gone; a file that cannot be read ends the stream without its end
/// line, so the reader throws the copy away.
pub(crate) async fn feed(data: PathBuf, paths: Vec<String>, head: Value, out: mpsc::Sender<Bytes>, log: Log) {
    let mut sum = Sha256::new();
    let send = |b: Vec<u8>, sum: &mut Sha256| {
        sum.update(&b);
        out.send(Bytes::from(b))
    };
    if send(format!("{head}\n").into_bytes(), &mut sum).await.is_err() {
        return;
    }
    let (mut files, mut bytes) = (0u64, 0u64);
    for p in paths {
        let path = data.join(&p);
        let read = tokio::task::spawn_blocking(move || read_whole(&path)).await;
        let body = match read {
            Ok(Ok(Some(b))) => b,
            Ok(Ok(None)) => continue,
            Ok(Err(e)) => {
                log.emit("backup_failed", json!({"kind": format!("{:?}", e.kind())}));
                return;
            }
            Err(_) => return,
        };
        let n = body.len() as u64;
        if send(format!("{}\n", json!({"path": p, "bytes": n})).into_bytes(), &mut sum).await.is_err() {
            return;
        }
        let mut body = body;
        body.push(b'\n');
        if send(body, &mut sum).await.is_err() {
            return;
        }
        files += 1;
        bytes += n;
    }
    let end = json!({"end": true, "files": files, "bytes": bytes, "sha256": format!("{:x}", sum.finalize())});
    let _ = out.send(Bytes::from(format!("{end}\n"))).await;
    log.emit("backup_sent", json!({"tier": head["tier"], "files": files, "bytes": bytes}));
}

/// The file the copies devices hold are kept in, in the data directory. In no tier.
const HELD_FILE: &str = "backup-held.json";
/// At most this many are kept (the oldest go).
const HELD_MAX: usize = 64;

/// The copies devices say they hold: one per device and tier, the latest.
pub(crate) struct Held {
    rows: Mutex<Vec<Value>>,
    data: Option<PathBuf>,
}

impl Held {
    /// Takes back the file in `data`; one that cannot be read starts empty.
    pub(crate) fn open(data: Option<PathBuf>) -> Held {
        let rows = data
            .as_deref()
            .and_then(|d| disk::read(d, HELD_FILE).ok().flatten())
            .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
            .unwrap_or_default();
        Held { rows: Mutex::new(rows), data }
    }

    pub(crate) fn rows(&self) -> Vec<Value> {
        self.rows.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Takes a body of `POST /v1/backup/held`; None when it does not fit. A full copy is also kept
    /// as a light one: the full tier holds the light one.
    pub(crate) fn take(&self, body: &Map<String, Value>, log: &Log) -> Option<()> {
        let device = body.get("device")?.as_str().filter(|d| is_name(d))?;
        let want = Want::parse(body.get("tier")?.as_str()?)?;
        let at = body.get("at")?.as_u64()?;
        let bytes = body.get("bytes")?.as_u64()?;
        let name = match body.get("name") {
            None | Some(Value::Null) => None,
            Some(Value::String(n)) => Some(n.chars().take(200).collect::<String>()),
            Some(_) => return None,
        };
        let row = |tier: Want| {
            let mut r = json!({"device": device, "tier": tier.as_str(), "at": at, "bytes": bytes});
            if let Some(n) = &name {
                r["name"] = json!(n);
            }
            r
        };
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        let tiers: &[Want] = if want == Want::Full { &[Want::Full, Want::Light] } else { &[Want::Light] };
        for t in tiers {
            rows.retain(|r| !(r["device"] == device && r["tier"] == t.as_str()));
            rows.push(row(*t));
        }
        if rows.len() > HELD_MAX {
            rows.sort_by_key(|r| std::cmp::Reverse(r["at"].as_u64()));
            rows.truncate(HELD_MAX);
        }
        rows.sort_by(|a, b| (a["device"].as_str(), a["tier"].as_str()).cmp(&(b["device"].as_str(), b["tier"].as_str())));
        if let Some(d) = &self.data {
            if let Err(e) = disk::write(d, HELD_FILE, &serde_json::to_vec(&*rows).unwrap_or_default()) {
                log.emit("save_failed", json!({"block": "backup", "kind": format!("{:?}", e.kind())}));
            }
        }
        Some(())
    }
}

/// UTC as `20261227T031500Z`.
pub fn stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let s = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table() {
        assert_eq!(tier_of("state"), Tier::Skip);
        assert_eq!(tier_of("prefs"), Tier::Light);
        assert_eq!(tier_of("inputs"), Tier::Full);
        // Something new is taken as private.
        assert_eq!(tier_of("something-new"), Tier::Full);
        assert!(Want::Full.has(Tier::Light) && Want::Full.has(Tier::Full) && !Want::Full.has(Tier::Skip));
        assert!(Want::Light.has(Tier::Light) && !Want::Light.has(Tier::Full));
        // Every builtin is in the table, so none is light or skipped by accident.
        for b in crate::builtin::table(&crate::Config::default()) {
            assert!(TIERS.iter().any(|(n, _)| *n == b.name()), "{} is not in TIERS", b.name());
        }
    }

    #[test]
    fn stamps() {
        assert_eq!(stamp(0), "19700101T000000Z");
        assert_eq!(stamp(1_798_000_000), "20261223T042640Z");
        assert_eq!(stamp(951_782_400), "20000229T000000Z");
    }

    #[test]
    fn files_and_cut_lines() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("inputs/sub")).unwrap();
        for f in ["inputs/2026-12.ndjson", "inputs/meta.json", "inputs/meta.json.tmp", "inputs/x.bad", "inputs/sub/a.json"] {
            fs::write(d.path().join(f), "{}\n{\"cut").unwrap();
        }
        assert_eq!(files_of(d.path(), "inputs"), ["inputs/2026-12.ndjson", "inputs/meta.json", "inputs/sub/a.json"]);
        assert_eq!(files_of(d.path(), "none"), Vec::<String>::new());
        assert_eq!(read_whole(&d.path().join("inputs/2026-12.ndjson")).unwrap().unwrap(), b"{}\n");
        assert_eq!(read_whole(&d.path().join("inputs/meta.json")).unwrap().unwrap(), b"{}\n{\"cut");
        assert_eq!(read_whole(&d.path().join("gone.json")).unwrap(), None);
    }
}
