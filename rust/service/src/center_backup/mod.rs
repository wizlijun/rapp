//! Backups of the center service on this device (reliability step 1 spec §9, §9.8): every 5 minutes a look at the
//! center in use; when a copy is due, its tier is fetched (`GET /v1/backup`) into
//! `<home>/center-backups/<store>/<time>-<tier>/`, the oldest past the count removed, and the center told
//! (`POST /v1/backup/held`). The center is reached the way `gather` reaches it. Also the IPC `center_backup`,
//! `center_backup_set` and `center_restore`.

pub mod plan;
pub mod unpack;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rapp_net::line::err;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::outbox::send::{self, Dial};
use crate::outbox::StateDial;
use crate::sink::Dest;
use crate::state::State;
use plan::{Book, Due, Seen, Tier, Took};
use unpack::{Got, Unpack, MANIFEST};

/// In the device's `local/`.
pub const DIR: &str = "center-backups";
/// The book of what was seen and taken, in [`DIR`].
const BOOK: &str = "state.json";
/// How often the center is looked at.
const TICK: Duration = Duration::from_secs(5 * 60);
/// The first look, this long after the start.
const START_AFTER: Duration = Duration::from_secs(30);
/// Connecting and the health check.
const WAIT: Duration = Duration::from_secs(10);
/// The most of the health reply read.
const HEALTH_MAX: usize = 256 * 1024;
/// A stream that sends nothing for this long is given up.
pub const STALL: Duration = Duration::from_secs(60);

/// The backups' part of the service's state.
#[derive(Default)]
pub struct Backups {
    wake: Notify,
    /// One round (or restore) at a time.
    busy: tokio::sync::Mutex<()>,
    /// What the last round came to.
    last: Mutex<Value>,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A copy being taken: written into `.part-<name>`, renamed to `<name>` once whole. Dropped before
/// that, the part is removed: no half copy is ever kept.
pub struct Snap {
    part: PathBuf,
    done: PathBuf,
    unpack: Option<Unpack>,
    error: Option<String>,
}

impl Snap {
    /// In `<root>/<store>/`; parts left by an earlier run are removed first.
    pub fn begin(root: &Path, store: &str, name: &str) -> std::io::Result<Snap> {
        let dir = root.join(store);
        unpack::make_dir(&dir)?;
        for d in plan::dirs(&dir) {
            if d.starts_with(".part-") {
                let _ = std::fs::remove_dir_all(dir.join(d));
            }
        }
        let part = dir.join(format!(".part-{name}"));
        Ok(Snap { unpack: Some(Unpack::new(part.clone())?), part, done: dir.join(name), error: None })
    }

    /// The next bytes; the first error is kept for [`Snap::commit`] and stops the stream.
    pub fn feed(&mut self, b: &[u8]) -> Result<(), &'static str> {
        let u = self.unpack.as_mut().ok_or("done")?;
        u.feed(b).map_err(|e| {
            self.error = Some(e);
            "bad stream"
        })
    }

    /// Checks the end, writes the manifest (with `extra`) and renames the part to its name.
    pub fn commit(mut self, extra: Value) -> Result<Got, String> {
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        let got = self.unpack.take().ok_or("done")?.finish()?;
        let mut manifest = json!({"head": got.head, "end": got.end, "files": got.files, "bytes": got.bytes, "parts": got.parts});
        if let (Some(m), Value::Object(e)) = (manifest.as_object_mut(), extra) {
            m.extend(e);
        }
        rapp_net::config::write_json(&self.part.join(MANIFEST), &manifest).map_err(|e| format!("{e:#}"))?;
        std::fs::rename(&self.part, &self.done).map_err(|e| format!("rename: {}", e.kind()))?;
        Ok(got)
    }
}

impl Drop for Snap {
    fn drop(&mut self) {
        if self.part.exists() {
            let _ = std::fs::remove_dir_all(&self.part);
        }
    }
}

fn load_book(root: &Path) -> Book {
    rapp_net::config::read_json_nofollow(&root.join(BOOK)).ok().flatten().unwrap_or_default()
}

fn save_book(root: &Path, book: &Book) -> Result<(), String> {
    rapp_net::config::write_json(&root.join(BOOK), book).map_err(|e| format!("{e:#}"))
}

/// Removes the copies of `tier` past the newest `keep` in `<root>/<store>`; the names removed.
pub fn prune(root: &Path, store: &str, tier: Tier, keep: usize) -> Vec<String> {
    let dir = root.join(store);
    let gone = plan::past(&plan::dirs(&dir), tier, keep);
    for g in &gone {
        let _ = std::fs::remove_dir_all(dir.join(g));
    }
    gone
}

/// A checked connection to the center service in use and its health: `(conn, health, own)`.
async fn reach(state: &Arc<State>) -> Result<(send::Conn, Value, bool), String> {
    let own_id = crate::sink::own_id(state);
    let dest = state.sinks.dest(own_id.as_deref()).ok_or("no_center")?;
    let own = matches!(dest, Dest::Local(_));
    let dial = StateDial { state: state.clone(), dest };
    let pipe = timeout(WAIT, dial.dial()).await.map_err(|_| "timeout")?.map_err(|_| "unreachable")?;
    let mut c = timeout(WAIT, send::connect(pipe)).await.map_err(|_| "timeout")?.map_err(str::to_string)?;
    let (code, body) = timeout(WAIT, c.get("/v1/health", HEALTH_MAX)).await.map_err(|_| "timeout")?.map_err(str::to_string)?;
    let health: Value = serde_json::from_slice(&body).map_err(|_| "bad health")?;
    if code != 200 {
        return Err(format!("health {code}"));
    }
    Ok((c, health, own))
}

/// `center.backup` and `center.backup_full` of `services.json`.
fn switches(state: &State) -> (bool, bool) {
    crate::companion::backup_switches(&state.home)
}

/// One look at the center: a copy taken when one is due (any time when `forced`). What it came to, also kept
/// for the status.
pub async fn round(state: &Arc<State>, forced: bool) -> Value {
    let _one = state.backups.busy.lock().await;
    let now = unix_now();
    let v = match look(state, forced, now).await {
        Ok(v) => v,
        Err(e) => json!({"ok": false, "error": e}),
    };
    let mut v = v;
    v["at"] = json!(now);
    let mut last = state.backups.last.lock().unwrap();
    // A copy taken is logged; a failure only when it is not the one of the round before (no center, every 5 minutes).
    if v.get("took").is_some() {
        state.log.event(Lvl::Info, "center_backup", v.clone());
    } else if v["ok"] == false && last["error"] != v["error"] {
        state.log.event(Lvl::Warn, "center_backup", v.clone());
    }
    *last = v.clone();
    v
}

async fn look(state: &Arc<State>, forced: bool, now: u64) -> Result<Value, String> {
    let (light, full) = switches(state);
    if !light {
        return Ok(json!({"ok": true, "off": true}));
    }
    let (mut c, health, own) = reach(state).await?;
    let Some(want) = plan::want(own, light, full) else { return Ok(json!({"ok": true, "off": true})) };
    let info = health.get("backup").ok_or("too_old")?;
    let store = info["store"].as_str().filter(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("no_store")?.to_string();
    let size = info["tiers"][want.tier.as_str()].as_u64().unwrap_or(0);
    let root = state.home.join(DIR);
    unpack::make_dir(&root).map_err(|e| format!("mkdir: {}", e.kind()))?;
    let mut book = load_book(&root);
    if !book.stores.contains_key(&store) {
        book.stores.insert(store.clone(), Seen { first: now, ..Seen::default() });
        save_book(&root, &book)?;
    }
    let seen = book.stores.get(&store).cloned().unwrap_or_default();
    let tier = want.tier.as_str();
    let took = match plan::due(now, &seen, want.tier, size, forced) {
        Due::Not => return Ok(json!({"ok": true, "waiting": true, "store": store, "tier": tier})),
        Due::Same => {
            let mut t = seen.took.get(tier).cloned().unwrap_or_default();
            t.checked = now;
            book.stores.entry(store.clone()).or_default().took.insert(tier.into(), t.clone());
            save_book(&root, &book)?;
            tell(state, &mut c, tier, &t).await;
            return Ok(json!({"ok": true, "same": true, "store": store, "tier": tier}));
        }
        Due::Take => {
            let name = plan::name(now, want.tier);
            let mut snap = Snap::begin(&root, &store, &name).map_err(|e| format!("mkdir: {}", e.kind()))?;
            let path = format!("/v1/backup?tier={tier}");
            let code = c.get_each(&path, STALL, |b| snap.feed(b)).await;
            match code {
                Ok(200) => {}
                Ok(409) => return Err("center_in_memory".into()),
                Ok(code) => return Err(format!("backup {code}")),
                Err(e) => return Err(snap.error.take().unwrap_or_else(|| e.to_string())),
            }
            let got = snap.commit(json!({"at": now, "store": store, "tier": tier, "size": size}))?;
            Took { at: now, checked: now, size, bytes: got.bytes, name }
        }
    };
    book.stores.entry(store.clone()).or_default().took.insert(tier.into(), took.clone());
    save_book(&root, &book)?;
    let gone = prune(&root, &store, want.tier, want.keep);
    tell(state, &mut c, tier, &took).await;
    Ok(json!({"ok": true, "store": store, "took": {"name": took.name, "tier": tier, "bytes": took.bytes}, "removed": gone}))
}

/// Tells the center this device holds `t`; a failure is only logged (it is told again next time).
async fn tell(state: &Arc<State>, c: &mut send::Conn, tier: &str, t: &Took) {
    let (id, name) = {
        let cfg = state.cfg.lock().unwrap();
        (cfg.id.clone(), cfg.name.clone())
    };
    let device = id.unwrap_or_else(|| name.clone());
    let body = json!({"device": device, "name": name, "tier": tier, "at": t.at, "bytes": t.bytes});
    match timeout(WAIT, c.post_json("/v1/backup/held", &body)).await {
        Ok(Ok((204, _))) => {}
        other => state.log.event(Lvl::Warn, "center_backup_held_failed", json!({"result": format!("{other:?}")})),
    }
}

/// The task: a look every 5 minutes, and at once when woken (a switch changed).
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(START_AFTER).await;
        loop {
            round(&state, false).await;
            tokio::select! {
                () = tokio::time::sleep(TICK) => {}
                () = state.backups.wake.notified() => {}
            }
        }
    })
}

/// The copies on this device: `[{store, name, tier, at, bytes, parts}]`, oldest first, from their manifests.
pub fn snapshots(root: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    for store in plan::dirs(root) {
        for name in plan::dirs(&root.join(&store)) {
            let Some(tier) = plan::tier_of(&name) else { continue };
            let m: Value = rapp_net::config::read_json_nofollow(&root.join(&store).join(&name).join(MANIFEST)).ok().flatten().unwrap_or_default();
            out.push(json!({
                "store": store, "name": name, "tier": tier.as_str(), "at": m["at"], "bytes": m["bytes"], "parts": m["parts"],
                "path": root.join(&store).join(&name).to_string_lossy(),
            }));
        }
    }
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    out
}

/// IPC `center_backup`: the switches, what this device takes, its copies, the last round and the center's
/// `backup` (who holds what). With `"op":"now"`, a copy is taken first (`round` in the reply).
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let round_v = match cmd["op"].as_str() {
        None | Some("status") => None,
        Some("now") => Some(round(state, true).await),
        Some(_) => return err("bad op"),
    };
    let mut v = status(state).await;
    if let Some(r) = round_v {
        v["round"] = r;
    }
    v
}

async fn status(state: &Arc<State>) -> Value {
    let (light, full) = switches(state);
    let center = timeout(WAIT, reach(state)).await.ok().and_then(Result::ok);
    let own = center.as_ref().map(|(_, _, own)| *own);
    let want = own.and_then(|own| plan::want(own, light, full));
    let root = state.home.join(DIR);
    json!({
        "ok": true,
        "light": light,
        "full": full,
        "own": own,
        "tier": want.map(|w| w.tier.as_str()),
        "keep": want.map(|w| w.keep),
        "dir": root.to_string_lossy(),
        "snapshots": snapshots(&root),
        "last": state.backups.last.lock().unwrap().clone(),
        "center": center.map(|(_, h, _)| h.get("backup").cloned().unwrap_or(Value::Null)),
    })
}

/// IPC `center_backup_set` (the owner only): `{"light":bool}` or `{"full":bool}`. Saved in
/// `services.json`, the task woken; the reply is the status.
pub async fn set_ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let (key, on) = match (cmd["light"].as_bool(), cmd["full"].as_bool()) {
        (Some(on), None) => ("backup", on),
        (None, Some(on)) => ("backup_full", on),
        _ => return err("bad request"),
    };
    if let Err(e) = crate::companion::set_backup_switch(state, key, on).await {
        return err(&e);
    }
    state.log.event(Lvl::Info, "center_backup_set", json!({"key": key, "on": on}));
    state.backups.wake.notify_one();
    status(state).await
}

/// IPC `center_restore` (the owner only): `{"from":"<absolute dir>"}`. The center here is turned off,
/// `rapp-center restore` run on its data directory, and the center turned on (spec §9.5). A restore that fails
/// leaves the data as it was and the center as it was.
pub async fn restore_ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(from) = cmd["from"].as_str().map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir()) else {
        return err("from 要写一个已有目录的绝对路径");
    };
    let Some(bin) = rapp_net::bins::find("rapp-center", state.bin_dir.as_deref()) else { return err("找不到 rapp-center") };
    let data = crate::companion::data_dir(&state.home).unwrap_or_else(|(d, _)| d);
    let _one = state.backups.busy.lock().await;
    let was_on = crate::companion::status(state, "state").await["on"] == true;
    let _ = crate::companion::set(state, "state", false).await;
    let out = rapp_net::proc::tokio_command(bin)
        .arg("restore")
        .arg("--from")
        .arg(&from)
        .arg("--data")
        .arg(&data)
        .stdin(std::process::Stdio::null())
        .output()
        .await;
    let restored = match &out {
        Ok(o) if o.status.success() => serde_json::from_slice::<Value>(o.stdout.trim_ascii()).ok(),
        _ => None,
    };
    let Some(restored) = restored else {
        let why = match &out {
            Ok(o) => serde_json::from_slice::<Value>(o.stderr.trim_ascii()).ok().and_then(|v| v["error"].as_str().map(str::to_string)).unwrap_or_else(|| String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => e.to_string(),
        };
        if was_on {
            let _ = crate::companion::set(state, "state", true).await;
        }
        state.log.event(Lvl::Warn, "center_restore_failed", json!({"error": why}));
        return err(&format!("没有恢复：{why}"));
    };
    let center = crate::companion::set(state, "state", true).await;
    state.log.event(Lvl::Info, "center_restored", json!({"replaced": restored["replaced"], "store": restored["store"]}));
    json!({"ok": true, "restored": restored, "running": center["running"], "error": center["error"]})
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = include_bytes!("../../../../services/center/api/samples/backup-light.stream");

    #[test]
    fn a_whole_copy_is_renamed_and_has_its_manifest() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Snap::begin(d.path(), "0123456789abcdef", "20261223T042640Z-light").unwrap();
        for c in SAMPLE.chunks(50) {
            s.feed(c).unwrap();
        }
        let got = s.commit(json!({"at": 1_798_000_000u64, "tier": "light"})).unwrap();
        let dir = d.path().join("0123456789abcdef/20261223T042640Z-light");
        assert!(dir.join("prefs.json").exists());
        let m: Value = serde_json::from_slice(&std::fs::read(dir.join(MANIFEST)).unwrap()).unwrap();
        assert_eq!((m["files"].as_u64(), m["bytes"].as_u64(), m["at"].as_u64()), (Some(got.files), Some(got.bytes), Some(1_798_000_000)));
        assert_eq!(plan::dirs(&d.path().join("0123456789abcdef")), ["20261223T042640Z-light"]);
        let listed = snapshots(d.path());
        assert_eq!((listed.len(), listed[0]["tier"].as_str(), listed[0]["bytes"].as_u64()), (1, Some("light"), Some(got.bytes)));
    }

    #[test]
    fn a_copy_cut_half_way_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let store = d.path().join("0123456789abcdef");
        {
            let mut s = Snap::begin(d.path(), "0123456789abcdef", "a-light").unwrap();
            s.feed(&SAMPLE[..SAMPLE.len() / 2]).unwrap();
            assert!(s.commit(json!({})).is_err());
        }
        assert_eq!(plan::dirs(&store), Vec::<String>::new());
        // Dropped without a commit (the connection went), too.
        {
            let mut s = Snap::begin(d.path(), "0123456789abcdef", "b-light").unwrap();
            s.feed(&SAMPLE[..10]).unwrap();
        }
        assert_eq!(plan::dirs(&store), Vec::<String>::new());
        // A part left by a crash goes at the next begin.
        std::fs::create_dir_all(store.join(".part-old")).unwrap();
        let _s = Snap::begin(d.path(), "0123456789abcdef", "c-light").unwrap();
        assert_eq!(plan::dirs(&store), [".part-c-light"]);
    }

    #[test]
    fn a_bad_stream_says_why() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Snap::begin(d.path(), "0123456789abcdef", "a-light").unwrap();
        assert_eq!(s.feed(b"{\"nope\":1}\n"), Err("bad stream"));
        assert_eq!(s.commit(json!({})).unwrap_err(), "not a backup stream");
    }

    #[test]
    fn pruning_keeps_the_newest_of_the_tier() {
        let d = tempfile::tempdir().unwrap();
        let store = d.path().join("s");
        for i in 0..9u64 {
            std::fs::create_dir_all(store.join(plan::name(1_798_000_000 + i * 60, if i < 5 { Tier::Light } else { Tier::Full }))).unwrap();
        }
        assert_eq!(prune(d.path(), "s", Tier::Light, 3).len(), 2);
        assert_eq!(prune(d.path(), "s", Tier::Full, 3).len(), 1);
        assert_eq!(plan::dirs(&store).len(), 6);
    }
}
