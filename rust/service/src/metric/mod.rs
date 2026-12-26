//! `rapp metric` (roundtable spec §10, §11; plan Task 17): the two bars over each avatar. The owner's metrics come from
//! outside (`metric_put`) and are kept by [`store`]; a Host's two are rApp's own, worked out on its device from what
//! its load and AI usage already say (`LD`: the device's headroom; `TK`: the tightest quota window of the subscription
//! the Host runs on, from readings already on the device), and written by that device to the center service as they are
//! now ([`now`], 峻哥 12-26). `metric_ls` lists this device's own as just worked out and every other device's from the
//! center service; without one (or when it cannot be read) it asks the devices this one reaches, as before.
//!
//! IPC: `metric_put {who?,name,abbr,value,level?,note?,ttl?}`, `metric_ls {who?,watch?}` →
//! `{"metrics":[…],"pick":{…},"names":{…},"center","snapshots"}` (`watch`: the round table or the chat list is open, the
//! 「有人在看」 signal of [`now`]; `snapshots`: `center`, or why the devices were asked instead),
//! `metric_rm {who?,name}`, `metric_pick {who?,names}`. `who` is `me` (the default) or a device, by name or id.

pub mod now;
pub mod store;

use std::sync::Arc;

use rapp_net::line::{err, ok};
use serde_json::{json, Map, Value};

use crate::ipc::Device;
use crate::state::State;

/// How long the headroom counts as current: the load is sampled every few seconds while the service runs (【我定的】).
pub const LOAD_TTL: u64 = 5 * 60;
/// How long a quota reading counts as current (【我定的】): it is read whenever the CLI talks to its provider, so an
/// idle hour leaves it standing; past that it is shown grey with its age.
pub const QUOTA_TTL: u64 = 3600;
/// The subscriptions a Host runs on, by the AI usage provider id: Claude Code, Codex and Antigravity (rt-now). Their
/// windows are what this device has read already (Claude Code's and agy's status line, Codex's session logs): nobody
/// asks a provider's servers for them (东家 12-25: no regular asks, an account could be shut for it).
pub const HOST_PROVIDERS: &[&str] = &["claude", "codex", "agy"];

/// Whose quota a Host running `program` counts on: its own provider; all of [`HOST_PROVIDERS`] for a program not known
/// (or no Host).
pub fn providers_for(program: Option<&str>) -> Vec<&'static str> {
    let mine = crate::host::maze::inputs::providers_of(program.unwrap_or(""));
    if mine.is_empty() { HOST_PROVIDERS.to_vec() } else { mine }
}

/// This device's `LD` and `TK` from its own load and AI usage replies (`load`, `ai_usage` as their IPC answers them),
/// `TK` of `providers`; worked out here, nothing asked of anyone.
pub fn own_metrics(id: &str, load: &Value, ai_usage: &Value, providers: &[&str], now: u64) -> Vec<Value> {
    let mut out = Vec::new();
    if load["ok"] == true {
        out.extend(builtin_load(&json!({"id": id, "load": load}), now));
    }
    if ai_usage["ok"] == true {
        out.extend(builtin_quota(&json!({"id": id, "ai_usage": ai_usage}), now, providers));
    }
    out
}

/// This device's id, name and its two as they are `now`; None without an id.
pub(crate) fn local_now(state: &State, now: u64) -> Option<now::Entry> {
    let (id, name) = {
        let cfg = state.cfg.lock().unwrap_or_else(|e| e.into_inner());
        (cfg.id.clone().filter(|i| !i.is_empty())?, cfg.name.clone())
    };
    let program = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.program.clone());
    let load = crate::load::serve::reply(state, false, false);
    let ai = crate::ai_usage::serve::reply(state);
    let ms = own_metrics(&id, &load, &ai, &providers_for(program.as_deref()), now);
    Some((id, name, ms))
}

/// Serializes the read-change-write of `metrics.json`.
static LOCAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    match cmd["cmd"].as_str().unwrap_or("") {
        "metric_put" => put(state, cmd).await,
        "metric_ls" => ls(state, cmd).await,
        "metric_rm" => rm(state, cmd).await,
        "metric_pick" => pick(state, cmd).await,
        _ => err("unknown cmd"),
    }
}

/// `me`, or the id of the device `who` names; `unknown name` when it names none.
fn who_of(state: &State, cmd: &Value) -> Result<String, Value> {
    let who = cmd["who"].as_str().unwrap_or("me");
    if who == "me" {
        return Ok("me".into());
    }
    match crate::ipc::device_or_id(state, who) {
        Device::Local => Ok(state.cfg.lock().unwrap().id.clone().unwrap_or_default()).and_then(|id| if id.is_empty() { Err(err("unknown name")) } else { Ok(id) }),
        Device::Remote(id, _) => Ok(id),
        Device::Unknown => Err(err("unknown name")),
    }
}

fn path(state: &State) -> std::path::PathBuf {
    state.home.join(store::FILE)
}

fn read_local(state: &State) -> Value {
    rapp_net::config::read_json::<Value>(&path(state)).ok().flatten().unwrap_or(Value::Null)
}

/// The document to read: the center service's when there is one and it answers (kept as this device's copy too),
/// else this device's. The second is how the center went: `ok`, `no_center`, or why not.
async fn read(state: &Arc<State>) -> (Value, &'static str) {
    match crate::center_doc::get_doc(state, store::DOC).await {
        Ok((_, data)) => {
            let _g = LOCAL.lock().await;
            if !data.is_null() {
                let _ = rapp_net::config::write_json(&path(state), &data);
            }
            (if data.is_null() { read_local(state) } else { data }, "ok")
        }
        Err(e) => (read_local(state), e),
    }
}

/// Applies `change` to this device's copy and to the center service's document; how the center went.
async fn write(state: &Arc<State>, change: &(dyn Fn(Value) -> Value + Sync)) -> Result<&'static str, Value> {
    {
        let _g = LOCAL.lock().await;
        let next = change(read_local(state));
        if let Err(e) = rapp_net::config::write_json(&path(state), &next) {
            state.log.msg(rapp_net::log::Lvl::Warn, format!("metric: {e:#}"));
            return Err(err("write"));
        }
    }
    let now_ms = crate::state::unix_now() * 1000;
    Ok(match crate::center_doc::edit_doc(state, store::DOC, now_ms, change).await {
        Ok(()) => "ok",
        Err(e) => e,
    })
}

async fn put(state: &Arc<State>, cmd: &Value) -> Value {
    let who = match who_of(state, cmd) {
        Ok(w) => w,
        Err(e) => return e,
    };
    let m = match store::metric_of(cmd, &who, crate::state::unix_now()) {
        Ok(m) => m,
        Err(e) => return err(e),
    };
    let (doc, _) = read(state).await;
    if store::too_many(&doc, &m) {
        return err("too many");
    }
    match write(state, &|d| store::put(d, &m)).await {
        Ok(center) => ok(json!({"metric": m, "center": center})),
        Err(e) => e,
    }
}

async fn rm(state: &Arc<State>, cmd: &Value) -> Value {
    let who = match who_of(state, cmd) {
        Ok(w) => w,
        Err(e) => return e,
    };
    let name = cmd["name"].as_str().unwrap_or("").to_string();
    if store::BUILTIN.contains(&name.as_str()) {
        return err("builtin");
    }
    let (doc, _) = read(state).await;
    if !store::has(&doc, &who, &name) && !store::has(&read_local(state), &who, &name) {
        return err("not found");
    }
    match write(state, &|d| store::rm(d, &who, &name)).await {
        Ok(center) => ok(json!({"who": who, "name": name, "center": center})),
        Err(e) => e,
    }
}

async fn pick(state: &Arc<State>, cmd: &Value) -> Value {
    let who = match who_of(state, cmd) {
        Ok(w) => w,
        Err(e) => return e,
    };
    let names = match store::pick_names(&cmd["names"]) {
        Ok(n) => n,
        Err(e) => return err(e),
    };
    match write(state, &|d| store::set_pick(d, &who, &names)).await {
        Ok(center) => ok(json!({"who": who, "names": names, "center": center})),
        Err(e) => e,
    }
}

async fn ls(state: &Arc<State>, cmd: &Value) -> Value {
    let who = match cmd.get("who").and_then(Value::as_str) {
        None => None,
        Some(_) => match who_of(state, cmd) {
            Ok(w) => Some(w),
            Err(e) => return e,
        },
    };
    if cmd["watch"] == true {
        now::looked(state);
    }
    let hosts = who.as_deref() != Some("me");
    let snaps = async {
        match hosts {
            true => Some(crate::center_doc::get_doc(state, now::DOC).await),
            false => None,
        }
    };
    let ((doc, center), snaps) = tokio::join!(read(state), snaps);
    let now = crate::state::unix_now();
    let mut metrics = store::listed(&doc, who.as_deref(), now);
    let mut names = Map::new();
    let mut whos: Vec<String> = Vec::new();
    if who.as_deref().is_none_or(|w| w == "me") {
        whos.push("me".into());
    }
    let mut snapshots = Value::Null;
    if let Some(snaps) = snaps {
        let local = local_now(state, now);
        let others = match snaps {
            Ok((_, d)) => {
                snapshots = json!("center");
                now::listed(&d, now)
            }
            Err(e) => {
                // No center service, or it could not be read: the devices this one reaches, as before.
                snapshots = json!(e);
                let mut ask = json!({});
                if let Some(w) = &who {
                    ask["devices"] = json!([w]);
                }
                let (loads, tokens) = tokio::join!(crate::ipc::load_all(state, &ask), crate::ipc::tokens_all(state, &ask));
                builtins(&loads, &tokens, now).into_iter().filter(|(id, _, _)| local.as_ref().is_none_or(|l| l.0 != *id)).collect()
            }
        };
        for (id, name, mut ms) in now::board(local, others) {
            if who.as_deref().is_some_and(|w| w != id) {
                continue;
            }
            names.insert(id.clone(), json!(name));
            if !whos.contains(&id) {
                whos.push(id);
            }
            metrics.append(&mut ms);
        }
    }
    for m in &metrics {
        if let Some(w) = m["who"].as_str().filter(|w| !whos.iter().any(|x| x == w)) {
            whos.push(w.to_string());
        }
    }
    let pick: Map<String, Value> = whos.iter().map(|w| (w.clone(), json!(store::pick_of(&doc, w)))).collect();
    ok(json!({"metrics": metrics, "pick": pick, "names": names, "center": center, "snapshots": snapshots}))
}

/// The level of the worst of `load`'s warnings.
fn worst(warnings: &Value) -> &'static str {
    let ws = warnings.as_array().map_or(&[][..], Vec::as_slice);
    if ws.iter().any(|w| w["level"] == "danger") {
        "danger"
    } else if ws.iter().any(|w| w["level"] == "warn") {
        "warn"
    } else {
        "ok"
    }
}

/// `LD` of a `load_all` row: its `load.headroom`, the level of its worst warning, the warning's words as the note.
/// None when the device sent no headroom (offline, switched off, too old, no sample yet).
pub fn builtin_load(row: &Value, now: u64) -> Option<Value> {
    let load = row.get("load").filter(|l| l.is_object())?;
    let headroom = load["headroom"].as_u64()?.min(100);
    let level = worst(&load["warnings"]);
    let at = load["at"].as_u64().filter(|a| *a > 0).unwrap_or(now);
    let mut m = json!({"who": row["id"], "name": "load", "abbr": "LD", "value": headroom, "level": level, "at": at, "ttl": LOAD_TTL, "from": "builtin"});
    if let Some(t) = load["tightest"].as_str() {
        m["tightest"] = json!(t);
    }
    if level != "ok" {
        let ws = load["warnings"].as_array().into_iter().flatten();
        if let Some(text) = ws.filter(|w| w["level"] == level).find_map(|w| w["text"].as_str()) {
            m["note"] = json!(text);
        }
    }
    Some(store::marked(m, now))
}

/// `TK` of a `tokens_all` row: of the windows of the subscriptions of `providers` (the one the Host runs on, see
/// [`providers_for`]), the one with the least left; `100 - used_pct` (a window past its reset counts as unused) and its
/// level. None without a reading.
pub fn builtin_quota(row: &Value, now: u64, providers: &[&str]) -> Option<Value> {
    let subs = row.get("ai_usage")?.get("subscriptions")?.as_array()?;
    let used = |w: &Value| if w["recovered"] == true { 0.0 } else { w["used_pct"].as_f64().unwrap_or(0.0) };
    let tight = subs
        .iter()
        .filter(|s| s["provider"].as_str().is_some_and(|p| providers.contains(&p)) && s["quota_link"] != false)
        .flat_map(|s| s["windows"].as_array().into_iter().flatten())
        .filter(|w| w["used_pct"].is_number())
        .max_by(|a, b| used(a).total_cmp(&used(b)))?;
    let left = (100.0 - used(tight)).clamp(0.0, 100.0).round();
    let level = match tight["level"].as_str() {
        _ if tight["recovered"] == true => "ok",
        Some(l @ ("warn" | "danger")) => l,
        _ => "ok",
    };
    let at = tight["read_at"].as_u64().unwrap_or(now);
    let mut m = json!({"who": row["id"], "name": "quota", "abbr": "TK", "value": left, "level": level, "at": at, "ttl": QUOTA_TTL, "from": "builtin"});
    if let Some(k) = tight["kind"].as_str() {
        m["window"] = json!(k);
    }
    if let Some(r) = tight["resets_at"].as_i64() {
        m["resets_at"] = json!(r);
    }
    Some(store::marked(m, now))
}

/// Each device `load_all` names, with its name and the built-in metrics it has: `LD` from `loads`, `TK` from `tokens`
/// (of any of [`HOST_PROVIDERS`]: which one another device's Host runs on is not in its row). Without a center service.
pub fn builtins(loads: &Value, tokens: &Value, now: u64) -> Vec<(String, String, Vec<Value>)> {
    let mut out: Vec<(String, String, Vec<Value>)> = Vec::new();
    for row in loads["devices"].as_array().into_iter().flatten().chain(tokens["devices"].as_array().into_iter().flatten()) {
        let Some(id) = row["id"].as_str().filter(|i| !i.is_empty()) else { continue };
        if !out.iter().any(|(i, _, _)| i == id) {
            out.push((id.to_string(), row["name"].as_str().unwrap_or("").to_string(), vec![]));
        }
        let ms = &mut out.iter_mut().find(|(i, _, _)| i == id).expect("pushed").2;
        let m = if row.get("load").is_some() { builtin_load(row, now) } else { builtin_quota(row, now, HOST_PROVIDERS) };
        if let Some(m) = m.filter(|m| !ms.iter().any(|x| x["name"] == m["name"])) {
            ms.push(m);
        }
    }
    for (_, _, ms) in &mut out {
        ms.sort_by_key(|m| if m["name"] == "load" { 0 } else { 1 });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Host on Claude Code.
    const CL: &[&str] = &["claude"];

    #[test]
    fn builtin_load_comes_from_headroom() {
        let row = json!({"id": "d1", "name": "mini", "load": {"at": 990, "headroom": 72, "tightest": "mem", "warnings": []}});
        let m = builtin_load(&row, 1000).unwrap();
        assert_eq!(
            m,
            json!({"who":"d1","name":"load","abbr":"LD","value":72,"level":"ok","at":990,"ttl":LOAD_TTL,"from":"builtin","tightest":"mem"})
        );
        // The worst warning gives the level and its words.
        let row = json!({"id": "d1", "load": {"at": 990, "headroom": 20, "warnings": [
            {"item":"cpu","level":"warn","text":"CPU 持续 90% 以上"},
            {"item":"disk:/","level":"danger","text":"磁盘快满了"}]}});
        let m = builtin_load(&row, 1000).unwrap();
        assert_eq!((&m["level"], &m["note"], &m["value"]), (&json!("danger"), &json!("磁盘快满了"), &json!(20)));
        let row = json!({"id": "d1", "load": {"at": 990, "headroom": 50, "warnings": [{"level":"warn","text":"偏热已持续 5 分钟"}]}});
        assert_eq!(builtin_load(&row, 1000).unwrap()["level"], "warn");
        // Old: stale. No headroom (offline, no sample): no metric at all, never a made-up one.
        assert_eq!(builtin_load(&json!({"id":"d1","load":{"at":10,"headroom":50}}), 10 + LOAD_TTL + 1).unwrap()["stale"], true);
        assert_eq!(builtin_load(&json!({"id":"d1","error":"offline"}), 1000), None);
        assert_eq!(builtin_load(&json!({"id":"d1","load":{"at":0,"items":{},"warnings":[]}}), 1000), None);
    }

    fn sub(provider: &str, windows: Value) -> Value {
        json!({"provider": provider, "name": provider, "quota_link": true, "windows": windows})
    }

    #[test]
    fn quota_is_the_tightest_window_left() {
        let row = json!({"id": "d1", "name": "mini", "ai_usage": {"subscriptions": [
            sub("claude", json!([
                {"kind":"5h","used_pct":40.0,"read_at":900,"level":"ok","resets_at":5000},
                {"kind":"week","used_pct":86.4,"read_at":950,"level":"warn","resets_at":90000}])),
            // Not what the Host runs on: left out, though tighter.
            sub("codex", json!([{"kind":"5h","used_pct":99.0,"read_at":950,"level":"danger"}])),
        ]}});
        let m = builtin_quota(&row, 1000, CL).unwrap();
        assert_eq!(
            m,
            json!({"who":"d1","name":"quota","abbr":"TK","value":14.0,"level":"warn","at":950,"ttl":QUOTA_TTL,"from":"builtin","window":"week","resets_at":90000})
        );
        // A window past its reset counts as unused.
        let row = json!({"id": "d1", "ai_usage": {"subscriptions": [sub("claude", json!([
            {"kind":"5h","used_pct":0.0,"recovered":true,"read_at":900,"level":"ok"},
            {"kind":"week","used_pct":30.0,"read_at":900,"level":"ok"}]))]}});
        assert_eq!((builtin_quota(&row, 1000, CL).unwrap()["value"].clone(), builtin_quota(&row, 1000, CL).unwrap()["window"].clone()), (json!(70.0), json!("week")));
        // Not linked, no windows, no snapshot: no metric (还没接入).
        let off = json!({"id":"d1","ai_usage":{"subscriptions":[{"provider":"claude","quota_link":false,"windows":[{"kind":"5h","used_pct":1.0}]}]}});
        assert_eq!(builtin_quota(&off, 1000, CL), None);
        assert_eq!(builtin_quota(&json!({"id":"d1","ai_usage":{"subscriptions":[sub("claude", json!([]))]}}), 1000, CL), None);
        assert_eq!(builtin_quota(&json!({"id":"d1","error":"component_off"}), 1000, CL), None);
        // An old reading is stale.
        let row = json!({"id": "d1", "ai_usage": {"subscriptions": [sub("claude", json!([{"kind":"5h","used_pct":10.0,"read_at":100,"level":"ok"}]))]}});
        assert_eq!(builtin_quota(&row, 100 + QUOTA_TTL + 1, CL).unwrap()["stale"], true);
    }

    #[test]
    fn builtins_go_by_device_load_first() {
        let loads = json!({"devices": [
            {"id":"a","name":"mini","local":true,"load":{"at":990,"headroom":72,"warnings":[]}},
            {"id":"b","name":"gpu","error":"offline"}]});
        let tokens = json!({"devices": [
            {"id":"a","name":"mini","ai_usage":{"subscriptions":[sub("claude", json!([{"kind":"5h","used_pct":10.0,"read_at":990,"level":"ok"}]))]}},
            {"id":"b","name":"gpu","error":"offline"}]});
        let b = builtins(&loads, &tokens, 1000);
        assert_eq!(b.len(), 2);
        assert_eq!((b[0].0.as_str(), b[0].1.as_str()), ("a", "mini"));
        assert_eq!(b[0].2.iter().map(|m| m["abbr"].as_str().unwrap()).collect::<Vec<_>>(), ["LD", "TK"]);
        assert_eq!((b[1].0.as_str(), b[1].2.len()), ("b", 0));
    }
    #[test]
    fn agy_and_codex_quota_come_from_readings_on_the_device() {
        // The AI usage snapshot as this device has it: agy's windows from its status line, Codex's from its session logs.
        let ai = json!({"ok": true, "subscriptions": [
            sub("claude", json!([{"kind":"5h","used_pct":90.0,"read_at":900,"level":"danger"}])),
            sub("agy", json!([{"kind":"5h","used_pct":35.0,"read_at":950,"level":"ok"},{"kind":"week","used_pct":60.0,"read_at":950,"level":"ok"}])),
            {"provider":"codex","name":"Codex","windows":[{"kind":"5h","used_pct":20.0,"read_at":940,"level":"ok","resets_at":4000}]},
        ]});
        let load = json!({"ok": true, "at": 990, "headroom": 55, "warnings": []});
        // A Host on agy shows agy's tightest window, not Claude Code's, though tighter.
        let ms = own_metrics("d1", &load, &ai, &providers_for(Some("agy")), 1000);
        assert_eq!(ms.iter().map(|m| (m["abbr"].clone(), m["value"].clone())).collect::<Vec<_>>(), [(json!("LD"), json!(55)), (json!("TK"), json!(40.0))]);
        assert_eq!(ms[1]["window"], "week");
        // Codex: not linkable, so no `quota_link`; its reading counts as it is.
        let ms = own_metrics("d1", &load, &ai, &providers_for(Some("codex")), 1000);
        assert_eq!((&ms[1]["value"], &ms[1]["at"], &ms[1]["resets_at"]), (&json!(80.0), &json!(940), &json!(4000)));
        // A program not known, or no Host: any of the three, the tightest.
        assert_eq!(providers_for(None), HOST_PROVIDERS);
        assert_eq!(providers_for(Some("opencode")), HOST_PROVIDERS);
        assert_eq!(own_metrics("d1", &load, &ai, &providers_for(None), 1000)[1]["value"], json!(10.0));
        // Neither reply: no bars, never made up.
        assert!(own_metrics("d1", &json!({"ok":false,"error":"no data"}), &json!({"ok":false,"error":"component_off"}), CL, 1000).is_empty());
    }

    /// 东家 12-25: no regular asks of Claude's, agy's or Codex's servers. The bars are worked out from what the device
    /// already has; the only way out of this module is the center service (center_doc) and, without one, the devices.
    #[test]
    fn nothing_here_asks_a_provider() {
        for (name, src) in [("mod.rs", include_str!("mod.rs")), ("now.rs", include_str!("now.rs")), ("store.rs", include_str!("store.rs"))] {
            let code = src.split("#[cfg(test)]").next().unwrap_or("");
            let code: String = code.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            for word in ["http://", "https://", "reqwest", "hyper::", "TcpStream", "ai_usage::serve::refresh", "AiUsageRefresh", "\"refresh\""] {
                assert!(!code.contains(word), "{name} has {word}");
            }
        }
    }
}
