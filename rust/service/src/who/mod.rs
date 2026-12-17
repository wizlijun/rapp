//! The directory on this device (spec 2026-12-14-rapp-who-directory-design §5.5, §7.3–§7.5): checking that this
//! device's services are alive and reporting it (`seen`), and copying the Host's scope from CORE.md into its Host entry.
//! `rapp who check` asks for it by IPC (`who_check`); the Host component runs the same each round of its patrol
//! ([`round`]). The center service is reached the way `gather` reaches it. The log has kinds and counts only, never
//! what an entry says.

pub(crate) mod procs;
mod scan;
#[cfg(test)]
mod tests;

use crate::outbox::send::{connect, Conn};
use crate::outbox::{Dial, StateDial};
use crate::state::State;
use procs::Proc;
use rapp_net::line::err;
use rapp_patrol::{round as patrol_round, scope, Config};
use rapp_who::{host_id, parse_id, Check, Id};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;

/// A dial with its health check, or one request, that takes longer than this has failed.
const WAIT: Duration = Duration::from_secs(10);
/// A port that does not take a connection within this is down (spec §7.3).
const PORT_WAIT: Duration = Duration::from_secs(1);
/// How long rapp-term has to say which terminals have a name.
const NAMED_WAIT: Duration = Duration::from_secs(5);
/// How long `ps` has.
const PS_WAIT: Duration = Duration::from_secs(5);
/// How long the Host's files have (CORE.md, rapp-host.json, the wake queue).
const FILES_WAIT: Duration = Duration::from_secs(5);
/// The most of an `all` reply read: 2000 entries of 16 KiB, with room.
const ALL_BYTES: usize = 64 << 20;
/// The CLI's copy of the last `all` (`<local>/who-cache.json`, `{"at","all"}`): what `check` goes by while the center
/// service cannot be reached.
const CACHE: &str = "who-cache.json";

/// One service of this device as `check` found it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CheckRow {
    pub id: String,
    pub title: String,
    /// None: cannot tell this time (two terminals of the name, rapp-term busy, no process table); not reported.
    pub up: Option<bool>,
    /// What was found, in a few words, for whoever reads `rapp who check`.
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct CheckOut {
    pub rows: Vec<CheckRow>,
    /// The titles of the services that were up at the last report and are down now (a first report that is down is not
    /// one: spec §7.5).
    pub flipped_down: Vec<String>,
    /// The center service took the reports (nothing to report counts, once it was reached).
    pub reported: bool,
    /// Why nothing was reported: `no_center`, `offline` or `too_old`.
    pub why: Option<&'static str>,
}

/// What this device is, for its Host entry.
#[derive(Debug, Clone)]
pub(crate) struct Me {
    pub device: String,
    pub device_name: String,
    /// The Host's name when its profile has none: its terminal's (spec §5.1).
    pub host_name: String,
}

/// What `check` looks at on this device, besides ports: given in, so the tests have their own.
pub(crate) trait Look: Send + Sync {
    /// rapp-term's answer to `{"op":"named","name"}`.
    fn named(&self, name: &str) -> impl Future<Output = Value> + Send;
    /// The process table; None when it cannot be had.
    fn procs(&self) -> impl Future<Output = Option<Vec<Proc>>> + Send;
}

struct StateLook(Arc<State>);

impl Look for StateLook {
    async fn named(&self, name: &str) -> Value {
        crate::term::local(&self.0, &json!({"op": "named", "name": name}), NAMED_WAIT).await
    }

    async fn procs(&self) -> Option<Vec<Proc>> {
        off_thread(PS_WAIT, procs::list).await.flatten()
    }
}

/// `f` on a thread of its own, given up after `wait` (not `spawn_blocking`: one that hangs would keep the service from
/// ending).
async fn off_thread<T: Send + 'static>(wait: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    crate::host::component::off_thread_for(wait, f).await
}

/// The way to the chosen center service, if there is one.
fn dest(state: &Arc<State>) -> Option<StateDial> {
    state.sinks.dest(crate::sink::own_id(state).as_deref()).map(|dest| StateDial { state: state.clone(), dest })
}

/// A checked connection to the service `d` reaches.
async fn open<D: Dial>(d: &D) -> Result<Conn, &'static str> {
    let pipe = timeout(WAIT, d.dial()).await.map_err(|_| "timeout")?.map_err(|_| "dial")?;
    timeout(WAIT, connect(pipe)).await.map_err(|_| "timeout")?
}

/// `GET /who/v1/all`; `too_old` when the service has no `who`.
async fn get_all(c: &mut Conn) -> Result<Value, &'static str> {
    let (status, body) = timeout(WAIT, c.get("/who/v1/all", ALL_BYTES)).await.map_err(|_| "timeout")??;
    match status {
        200 => serde_json::from_slice(&body).map_err(|_| "reply"),
        404 => Err("too_old"),
        _ => Err("status"),
    }
}

/// This device's services in `all`, by id.
fn my_services<'a>(all: &'a Value, device: &str) -> Vec<(&'a str, &'a Map<String, Value>)> {
    let Some(entries) = all["entries"].as_object() else { return Vec::new() };
    let mut out: Vec<(&str, &Map<String, Value>)> = entries
        .iter()
        .filter(|(id, _)| matches!(parse_id(id), Some(Id::Svc { device: d, .. }) if d == device))
        .filter_map(|(id, e)| Some((id.as_str(), e["rec"].as_object()?)))
        .collect();
    out.sort_by_key(|(id, _)| *id);
    out
}

/// The Host entry of `device` in `all`: its version and record.
fn host_entry(all: &Value, device: &str) -> Option<(u64, Map<String, Value>)> {
    let e = &all["entries"][host_id(device)];
    Some((e["v"].as_u64()?, e["rec"].as_object()?.clone()))
}

/// Whether a check of `name` (from `rapp who` as it is written) names a running app: `/<name>.app/` in its path on macOS,
/// the process's own name elsewhere.
fn app_runs(procs: &[Proc], name: &str) -> bool {
    let name = name.strip_suffix(".app").unwrap_or(name);
    if cfg!(target_os = "macos") {
        let part = format!("/{name}.app/");
        procs.iter().any(|p| p.comm.contains(&part))
    } else {
        procs::has_process(procs, name)
    }
}

/// Whether something answers at port `p` on this device: on 127.0.0.1 or on ::1 (a Node or Vite server bound to
/// `localhost` may listen on ::1 only). Both are tried at once, each for at most [`PORT_WAIT`], returning as soon as
/// either answers so a single-stack listener does not wait out the other family's timeout on Windows.
pub(crate) async fn port_answers(p: u16) -> bool {
    let at = |ip: std::net::IpAddr| async move { matches!(timeout(PORT_WAIT, tokio::net::TcpStream::connect((ip, p))).await, Ok(Ok(_))) };
    let mut v4 = std::pin::pin!(at(std::net::Ipv4Addr::LOCALHOST.into()));
    let mut v6 = std::pin::pin!(at(std::net::Ipv6Addr::LOCALHOST.into()));
    tokio::select! {
        ok = &mut v4 => ok || v6.await,
        ok = &mut v6 => ok || v4.await,
    }
}

/// The checks of `services`, all at once. rapp-term is asked once per name, the process table read once.
async fn check_all<L: Look>(look: &L, services: &[(&str, &Map<String, Value>)]) -> Vec<CheckRow> {
    let checks: Vec<Option<Check>> = services.iter().map(|(_, r)| r.get("check").and_then(Check::from_value)).collect();
    let mut ports = tokio::task::JoinSet::new();
    for (i, c) in checks.iter().enumerate() {
        if let Some(Check::Port(p)) = c {
            let p = *p;
            ports.spawn(async move {
                (i, port_answers(p).await)
            });
        }
    }
    let needs_procs = checks.iter().any(|c| matches!(c, Some(Check::App(_) | Check::Process(_))));
    let procs = if needs_procs { look.procs().await } else { None };
    let mut named: HashMap<&str, Value> = HashMap::new();
    let mut found: Vec<(Option<bool>, String)> = Vec::with_capacity(services.len());
    for c in &checks {
        let r = match c {
            None => (None, "核对方式写得不对，没法核对".to_string()),
            // Filled in below.
            Some(Check::Port(_)) => (None, String::new()),
            Some(Check::Term(name)) => {
                if !named.contains_key(name.as_str()) {
                    named.insert(name, look.named(name).await);
                }
                term_found(&named[name.as_str()], name)
            }
            Some(Check::App(name) | Check::Process(name)) => match &procs {
                None if !procs::SUPPORTED => (None, "这台还不支持".to_string()),
                None => (None, "看不到这台在跑哪些程序".to_string()),
                Some(ps) => {
                    let up = if matches!(c, Some(Check::App(_))) { app_runs(ps, name) } else { procs::has_process(ps, name) };
                    (Some(up), if up { format!("「{name}」在跑") } else { format!("「{name}」没在跑") })
                }
            },
        };
        found.push(r);
    }
    while let Some(Ok((i, up))) = ports.join_next().await {
        let Some(Check::Port(p)) = &checks[i] else { continue };
        found[i] = (Some(up), if up { format!("端口 {p} 连得上") } else { format!("端口 {p} 连不上") });
    }
    services
        .iter()
        .zip(found)
        .map(|((id, rec), (up, note))| {
            let title = rec.get("title").and_then(Value::as_str).or_else(|| rec.get("name").and_then(Value::as_str)).unwrap_or(id);
            CheckRow { id: id.to_string(), title: title.to_string(), up, note }
        })
        .collect()
}

/// What rapp-term's `named` answer says of the terminal `name`: one is up, none is down; more than one, a busy holder
/// or an error cannot be told (spec §7.3).
fn term_found(v: &Value, name: &str) -> (Option<bool>, String) {
    if v["ok"] != true {
        return (None, "看不到终端".into());
    }
    let n = v["terms"].as_array().map_or(0, Vec::len);
    if n > 1 {
        return (None, format!("有 {n} 个终端叫「{name}」，认不准"));
    }
    if v["busy"] == true {
        return (None, "有终端没有回应，看不清".into());
    }
    if n == 1 {
        (Some(true), format!("终端「{name}」开着"))
    } else {
        (Some(false), format!("没有叫「{name}」的终端"))
    }
}

/// The checks of this device's services in `all`, and, with `c`, the report of what could be told. `now`: milliseconds.
async fn check_on<L: Look>(c: Option<&mut Conn>, all: &Value, look: &L, device: &str, now: u64) -> CheckOut {
    let services = my_services(all, device);
    let rows = check_all(look, &services).await;
    let mut out = CheckOut { rows, ..Default::default() };
    let Some(c) = c else { return out };
    let items: Vec<Value> = out
        .rows
        .iter()
        .filter_map(|r| r.up.map(|up| json!({"id": r.id, "state": if up { "up" } else { "down" }, "at": now})))
        .collect();
    if items.is_empty() {
        out.reported = true;
        return out;
    }
    let Ok(Ok((200, body))) = timeout(WAIT, c.post_json("/who/v1/seen", &json!({"items": items}))).await else {
        out.why = Some("offline");
        return out;
    };
    out.reported = true;
    let flipped = serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["flipped"].as_array().cloned()).unwrap_or_default();
    for f in flipped {
        let Some(id) = f["id"].as_str() else { continue };
        // Up before, down now: a first report that is down is history only.
        if f["state"] == "down" && all["seen"][id]["state"] == "up" {
            if let Some(r) = out.rows.iter().find(|r| r.id == id) {
                out.flipped_down.push(r.title.clone());
            }
        }
    }
    out
}

/// `check` with the center service `dial` reaches (None: none is chosen): its `all`, else the CLI's copy in `home`, to
/// know which services are this device's; reported only when the center service was reached.
pub(crate) async fn check_with<D: Dial, L: Look>(dial: Option<&D>, look: &L, device: &str, home: Option<&Path>, now: u64) -> CheckOut {
    let mut why = "no_center";
    if let Some(d) = dial {
        match open(d).await {
            Ok(mut c) => match get_all(&mut c).await {
                Ok(all) => return check_on(Some(&mut c), &all, look, device, now).await,
                Err("too_old") => why = "too_old",
                Err(_) => why = "offline",
            },
            Err(_) => why = "offline",
        }
    }
    let all = match home {
        Some(h) => cached_all(h).await,
        None => Value::Null,
    };
    let mut out = check_on(None, &all, look, device, now).await;
    out.why = Some(why);
    out
}

/// The `all` in the CLI's copy in `home`; null when there is none.
async fn cached_all(home: &Path) -> Value {
    let p = home.join(CACHE);
    off_thread(FILES_WAIT, move || std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()))
        .await
        .flatten()
        .map(|v| v["all"].clone())
        .unwrap_or(Value::Null)
}

/// The directory as the center service `dial` reaches has it now, else as the CLI's copy in `home` last had it.
async fn all_or_cached<D: Dial>(dial: Option<&D>, home: &Path) -> Value {
    if let Some(d) = dial {
        if let Ok(mut c) = open(d).await {
            if let Ok(all) = get_all(&mut c).await {
                return all;
            }
        }
    }
    cached_all(home).await
}

/// [`check_with`], and what it found stopped queued to wake the Host in `host` (None: no Host on this device), as the
/// patrol's round does: `rapp who check` run by hand takes the center service's one report of the flip, so the next
/// round would not see it. The Host component reads the queue at its next look.
pub(crate) async fn check_and_wake<D: Dial, L: Look>(
    dial: Option<&D>,
    look: &L,
    device: &str,
    home: Option<&Path>,
    host: Option<&Path>,
    now: u64,
) -> CheckOut {
    let out = check_with(dial, look, device, home, now).await;
    if let Some(dir) = host {
        queue_down(dir, &out.flipped_down).await;
    }
    out
}

/// This device's checks, reported to the chosen center service.
pub(crate) async fn check(state: &Arc<State>) -> Result<CheckOut, String> {
    let device = crate::sink::own_id(state).ok_or("这台电脑还没有设备 ID")?;
    let look = StateLook(state.clone());
    let host = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.dir.clone());
    let now = crate::state::unix_now() * 1000 + sub_ms();
    Ok(check_and_wake(dest(state).as_ref(), &look, &device, Some(&state.home), host.as_deref(), now).await)
}

/// The milliseconds of now past its second.
fn sub_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| u64::from(d.subsec_millis()))
}

/// IPC `who_check`: `{"ok":true,"rows":[{"id","title","up","note"}],"reported":bool}`, `up` null when it cannot be told;
/// `why` (`no_center`, `offline`, `too_old`) when nothing was reported.
pub(crate) async fn check_ipc(state: &Arc<State>, _cmd: &Value) -> Value {
    match check(state).await {
        Ok(out) => out_json(&out),
        Err(e) => err(&e),
    }
}

fn out_json(out: &CheckOut) -> Value {
    let rows: Vec<Value> = out.rows.iter().map(|r| json!({"id": r.id, "title": r.title, "up": r.up, "note": r.note})).collect();
    let mut v = json!({"ok": true, "rows": rows, "reported": out.reported});
    if let Some(why) = out.why {
        v["why"] = json!(why);
    }
    v
}

/// IPC `who_scan`: `{"ok":true,"supported":bool,"ports":[{"port","pid","comm","term","app"}]}`, `term` and `app` null when
/// the port's process is in no terminal or app; the ports this device listens on that neither the directory nor rApp
/// itself has (spec §7.3).
pub(crate) async fn scan_ipc(state: &Arc<State>, _cmd: &Value) -> Value {
    match scan::scan(state).await {
        Ok(out) => scan::out_json(&out),
        Err(e) => err(&e),
    }
}

/// The scope in CORE.md and the Host's name (its profile's, else `fallback`), read off the async threads.
async fn read_host(dir: &Path, fallback: &str) -> Result<(String, String), String> {
    let (dir, fallback) = (dir.to_path_buf(), fallback.to_string());
    off_thread(FILES_WAIT, move || {
        let scope = scope::read(&dir)?.text;
        let name = Config::load(&dir).ok().and_then(|c| c.profile).and_then(|p| p.name).filter(|n| !n.trim().is_empty());
        Ok((scope, name.unwrap_or(fallback)))
    })
    .await
    .unwrap_or_else(|| Err("读 Host 目录太慢".into()))
}

/// The Host entry `me` should have, from the one there (`None`: there is none): `scope`, `name` and `device_name` as
/// they are now, the rest (`duties`, `note`) kept. None when nothing is to be written: it is the same, or there is none
/// and no scope to make one for.
fn host_wanted(there: Option<&Map<String, Value>>, me: &Me, scope: &str, name: &str) -> Option<Map<String, Value>> {
    if there.is_none() && scope.is_empty() {
        return None;
    }
    let mut rec = there.cloned().unwrap_or_else(|| {
        let mut r = Map::new();
        r.insert("duties".into(), json!([]));
        r
    });
    rec.insert("device".into(), json!(me.device));
    rec.insert("device_name".into(), json!(me.device_name));
    rec.insert("name".into(), json!(name));
    if scope.is_empty() {
        rec.remove("scope");
    } else {
        rec.insert("scope".into(), json!(scope));
    }
    (Some(&rec) != there).then_some(rec)
}

/// Writes `me`'s Host entry when it is not as it should be, against `all` as read on `c`; on a 409 (someone else wrote
/// it meanwhile: `rapp who duty add`) reads again and tries once more. True: written.
async fn sync_on(c: &mut Conn, mut all: Value, me: &Me, scope: &str, name: &str) -> Result<bool, String> {
    let id = host_id(&me.device);
    for again in [false, true] {
        if again {
            all = get_all(c).await.map_err(|e| format!("读目录失败（{e}）"))?;
        }
        let there = host_entry(&all, &me.device);
        let Some(rec) = host_wanted(there.as_ref().map(|(_, r)| r), me, scope, name) else { return Ok(false) };
        let base = there.map_or(0, |(v, _)| v);
        let path = format!("/who/v1/entry/{id}?base={base}");
        match timeout(WAIT, c.put_json(&path, &Value::Object(rec))).await {
            Ok(Ok(200)) => return Ok(true),
            Ok(Ok(409)) => continue,
            Ok(Ok(s)) => return Err(format!("中心服务没收（{s}）")),
            Ok(Err(e)) => return Err(format!("中心服务没回（{e}）")),
            Err(_) => return Err("中心服务没回（timeout）".into()),
        }
    }
    Err("目录刚被改过，下一轮再抄".into())
}

/// Copies the scope of the Host in `dir` (and its name, this device's name) into its Host entry, when they differ.
pub(crate) async fn sync_host_with<D: Dial>(dial: &D, dir: &Path, me: &Me) -> Result<bool, String> {
    let (scope, name) = read_host(dir, &me.host_name).await?;
    let mut c = open(dial).await.map_err(|e| format!("中心服务连不上（{e}）"))?;
    let all = get_all(&mut c).await.map_err(|e| format!("读目录失败（{e}）"))?;
    sync_on(&mut c, all, me, &scope, &name).await
}

/// This device as its Host entry has it; Err without a device id or a Host.
fn me(state: &State) -> Result<Me, String> {
    let device = crate::sink::own_id(state).ok_or("这台电脑还没有设备 ID")?;
    let host_name = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.name.clone()).ok_or("Host 没开")?;
    Ok(Me { device, device_name: state.own_name.name.get(), host_name })
}

/// [`sync_host_with`] to the chosen center service, for the Host in `dir` (the settings page, right after the scope is
/// saved). True: written.
pub(crate) async fn sync_host(state: &Arc<State>, dir: &Path) -> Result<bool, String> {
    let me = me(state)?;
    let d = dest(state).ok_or("没有选中心服务")?;
    sync_host_with(&d, dir, &me).await
}

/// How a round of the patrol's part went, for the log (never what an entry says).
#[derive(Debug, Default)]
pub(crate) struct RoundOut {
    /// What was queued to wake the Host: 「服务 <title> 停了」.
    pub wakes: Vec<String>,
    /// Whether there was anything to do: a service or Host entry of this device, or a scope.
    pub ran: bool,
    /// The Host entry: written or not, or why it failed.
    pub synced: Option<Result<bool, String>>,
    pub reported: bool,
    /// Why the center service could not be had.
    pub failed: Option<&'static str>,
}

/// A line for a wake: on one line.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The patrol's part (spec §5.5, §7.5), without the component: nothing when the directory has no service or Host entry
/// of this device and the Host has no scope; else the Host entry copied, the services checked and reported, and each
/// that went from up to down queued in `dir` to wake the Host.
pub(crate) async fn round_with<D: Dial, L: Look>(dial: Option<&D>, look: &L, dir: &Path, me: &Me, now: u64) -> RoundOut {
    let mut out = RoundOut::default();
    let Some(d) = dial else {
        out.failed = Some("no_center");
        return out;
    };
    let mut c = match open(d).await {
        Ok(c) => c,
        Err(_) => {
            out.failed = Some("offline");
            return out;
        }
    };
    let all = match get_all(&mut c).await {
        Ok(all) => all,
        Err(e) => {
            out.failed = Some(if e == "too_old" { "too_old" } else { "offline" });
            return out;
        }
    };
    let host = read_host(dir, &me.host_name).await;
    let has_scope = host.as_ref().is_ok_and(|(s, _)| !s.is_empty());
    if my_services(&all, &me.device).is_empty() && host_entry(&all, &me.device).is_none() && !has_scope {
        return out;
    }
    out.ran = true;
    out.synced = Some(match host {
        Ok((scope, name)) => sync_on(&mut c, all.clone(), me, &scope, &name).await,
        Err(e) => Err(e),
    });
    let checked = check_on(Some(&mut c), &all, look, &me.device, now).await;
    out.reported = checked.reported;
    out.wakes = queue_down(dir, &checked.flipped_down).await;
    out
}

/// 「服务 <title> 停了」 for each of `titles` (services that went from up to down), queued in `dir` to wake the Host:
/// the center service tells a flip once, so whoever reported it queues it. What was queued.
async fn queue_down(dir: &Path, titles: &[String]) -> Vec<String> {
    let mut queued = Vec::new();
    for title in titles {
        let reason = format!("服务 {} 停了", one_line(title));
        let (dir, r) = (dir.to_path_buf(), reason.clone());
        if matches!(off_thread(FILES_WAIT, move || patrol_round::queue_wake(&dir, &r)).await, Some(Ok(()))) {
            queued.push(reason);
        }
    }
    queued
}

/// [`round_with`] on this device, for the Host in `dir` whose terminal is called `host_name`.
pub(crate) async fn round(state: &Arc<State>, dir: &Path, host_name: &str) -> RoundOut {
    let Some(device) = crate::sink::own_id(state) else {
        return RoundOut { failed: Some("no_id"), ..Default::default() };
    };
    let me = Me { device, device_name: state.own_name.name.get(), host_name: host_name.to_string() };
    let look = StateLook(state.clone());
    let now = crate::state::unix_now() * 1000 + sub_ms();
    round_with(dest(state).as_ref(), &look, dir, &me, now).await
}
