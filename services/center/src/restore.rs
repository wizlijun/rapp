//! `rapp-center restore --from <snapshot> --data <dir>` (reliability step 1 spec §9.5, §9.8): the data
//! directory is renamed aside (never deleted), the snapshot copied in, and every builtin given a new
//! `store`, so each app takes it as another center and hands in again what it holds. The file
//! formats are this service's own, so the store is changed here, not by `rapp-service`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::backup::stamp;
use crate::builtin::{self, Disk};
use crate::web::{is_store, new_store};
use crate::{disk, Config};

/// The manifest a device writes beside the files of a snapshot; not a builtin's.
pub const MANIFEST: &str = "backup.json";

/// Every builtin's file or directory name, with whether it is a directory.
fn places() -> Vec<(&'static str, &'static str, bool)> {
    builtin::table(&Config::default())
        .iter()
        .map(|b| match b.disk() {
            Disk::File(f) | Disk::FileAndDir(f, _) => (b.name(), f, false),
            Disk::Dir(d) => (b.name(), d, true),
        })
        .collect()
}

/// Restores `from` into `data`. Ok: `{"ok":true,"replaced":<path>|null,"store":<prefs store>|null,"stores":{…}}`.
/// Err: why, with `data` as it was (a copy that fails half way is undone).
pub fn run(from: &Path, data: &Path, now: u64) -> Result<Value, String> {
    if !from.is_dir() {
        return Err(format!("没有这个目录：{}", from.display()));
    }
    if !places().iter().any(|(_, p, _)| from.join(p).exists()) {
        return Err(format!("{} 里没有中心服务的数据", from.display()));
    }
    let has_files = fs::read_dir(data).map(|mut rd| rd.next().is_some());
    let replaced = match has_files {
        Ok(true) => {
            let to = aside(data, now);
            fs::rename(data, &to).map_err(|e| format!("改名失败：{e}"))?;
            Some(to)
        }
        Ok(_) => {
            let _ = fs::remove_dir(data);
            None
        }
        Err(_) => None,
    };
    let undo = |why: String| {
        let _ = fs::remove_dir_all(data);
        if let Some(r) = &replaced {
            let _ = fs::rename(r, data);
        }
        why
    };
    copy(from, data, true).map_err(|e| undo(format!("拷贝失败：{e}")))?;
    let stores = restore_stores(data).map_err(|e| undo(format!("换 store 失败：{e}")))?;
    Ok(json!({
        "ok": true,
        "replaced": replaced.map(|r| r.to_string_lossy().into_owned()),
        "store": stores.get("prefs").cloned().unwrap_or(Value::Null),
        "stores": stores,
    }))
}

/// `<parent>/<name>.replaced-<time>`, with `-2`, `-3`… when that is taken.
fn aside(data: &Path, now: u64) -> PathBuf {
    let name = data.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "center".into());
    let base = data.with_file_name(format!("{name}.replaced-{}", stamp(now)));
    let mut p = base.clone();
    let mut n = 2;
    while p.exists() {
        p = PathBuf::from(format!("{}-{n}", base.display()));
        n += 1;
    }
    p
}

/// Copies the regular files and directories under `from` (not the manifest at the top, no links)
/// into `to`: directories 0700, files 0600.
fn copy(from: &Path, to: &Path, top: bool) -> std::io::Result<()> {
    disk::make_dir(to)?;
    for e in fs::read_dir(from)?.flatten() {
        let name = e.file_name();
        let Some(n) = name.to_str() else { continue };
        if top && n == MANIFEST {
            continue;
        }
        let m = fs::symlink_metadata(e.path())?;
        if m.is_dir() {
            copy(&e.path(), &to.join(n), false)?;
        } else if m.is_file() {
            disk::write(to, n, &fs::read(e.path())?)?;
        }
    }
    Ok(())
}

/// Gives each builtin that has a `store` a new one: in its file (`prefs.json`, `pins.json`) or in
/// its directory's `meta.json`; every other field (`seq` too) stays. The new stores by builtin.
fn restore_stores(data: &Path) -> std::io::Result<Map<String, Value>> {
    let mut out = Map::new();
    for (name, place, is_dir) in places() {
        let (dir, file) = if is_dir { (data.join(place), "meta.json".to_string()) } else { (data.to_path_buf(), place.to_string()) };
        let Ok(Some(bytes)) = disk::read(&dir, &file) else { continue };
        let Ok(Value::Object(mut m)) = serde_json::from_slice::<Value>(&bytes) else { continue };
        if !m.get("store").and_then(Value::as_str).is_some_and(is_store) {
            continue;
        }
        let store = new_store();
        m.insert("store".into(), json!(store));
        disk::write(&dir, &file, &serde_json::to_vec(&m).unwrap_or_default())?;
        out.insert(name.to_string(), json!(store));
    }
    Ok(out)
}

/// The `restore` command line: 0 done (one JSON line on stdout), 1 failed (one on stderr), 2 bad
/// arguments.
pub fn cli(args: &[String]) -> i32 {
    let (mut from, mut data) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (a.as_str(), it.next()) {
            ("--from", Some(v)) => from = Some(PathBuf::from(v)),
            ("--data", Some(v)) => data = Some(PathBuf::from(v)),
            _ => {
                eprintln!("用法：rapp-center restore --from <快照目录> --data <数据目录>");
                return 2;
            }
        }
    }
    let (Some(from), Some(data)) = (from, data) else {
        eprintln!("用法：rapp-center restore --from <快照目录> --data <数据目录>");
        return 2;
    };
    match run(&from, &data, crate::unix_now()) {
        Ok(v) => {
            println!("{v}");
            0
        }
        Err(e) => {
            eprintln!("{}", json!({"ok": false, "error": e}));
            1
        }
    }
}
