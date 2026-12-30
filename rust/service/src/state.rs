//! State shared by the peer server, the workers and IPC.

use crate::config::Config;
use crate::workers::Workers;
use rapp_conn::Paired;
use rapp_net::log::{Log, Lvl};
use rapp_wire::{Fp, Identity, Key};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{watch, Notify};

/// How long a device let in on the password stays in `status`'s `paired_new` (「需要你」, SF-261213-31 ①): a week.
const PAIRED_NEW_SECS: u64 = 7 * 24 * 3600;

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Who is on the other end of a request: B's address, its self-declared name, and the path.
#[derive(Clone, Debug)]
pub struct Peer {
    pub addr: String,
    /// "自称" (observability spec §4.1): whatever B sent, never checked.
    pub name: Option<String>,
    /// The device id B gave in its hello (9 digits), self-declared, shown to the GUI to look up
    /// B's name; never used for trust. None on `rapp/1` or when B sent none.
    pub id: Option<String>,
    /// "lan" | "direct"; "direct" now only shows on `auth_fail` lines (public sources cannot authenticate).
    pub path: &'static str,
    /// The device's fingerprint on a `rapp/2` connection; None on `rapp/1`.
    pub fp: Option<Fp>,
    /// Let in without having logged in here, as a guest of the center service only (center spec §11, [`crate::peer::guest_may`]).
    pub guest: bool,
}

impl Peer {
    /// `{"peer","name"?,"path"}` plus `more` (an object), for log events.
    /// `session_start` / `session_end` fields (observability spec §4.1), with `fp8` when there is one (security patrol
    /// spec §7.2.2).
    pub fn session_fields(&self, app: &str, side: bool, sid: u64) -> Value {
        let mut more = json!({"app": app, "sid": sid});
        if side {
            more["side"] = json!(true);
        }
        self.with_fp8(self.fields(more))
    }

    /// `v` plus `"fp8"`, the first 8 hex digits of the device's fingerprint, when there is one.
    pub fn with_fp8(&self, mut v: Value) -> Value {
        if let Some(fp) = self.fp {
            v["fp8"] = json!(fp.short());
        }
        v
    }

    pub fn fields(&self, more: Value) -> Value {
        let mut v = json!({"peer": self.addr, "path": self.path});
        if let Some(n) = &self.name {
            v["name"] = json!(n);
        }
        if let Some(id) = &self.id {
            v["id"] = json!(id);
        }
        if let Value::Object(m) = more {
            v.as_object_mut().expect("object").extend(m);
        }
        v
    }
}

pub struct Session {
    pub peer: Peer,
    pub app: String,
    /// The worker it is on: `app`, or `screen@<uid>` for a `desktop:` that shows the Mac's screen. Yields and
    /// take-overs go by it, so the owner's own desktop and a screen host never take each other over.
    pub worker: String,
    /// A file-transfer side connection, not a viewing session.
    pub side: bool,
    pub since: u64,
    pub kick: Arc<Notify>,
    /// Set when the worker said this session was taken over: by whom, if it said.
    pub taken: Option<Option<String>>,
    /// Woken when `taken` is set.
    pub taken_notify: Arc<Notify>,
    /// Opened on the Mac's screen, not on the owner's own desktop: moved when the screen changes (`crate::screen`).
    pub follow: bool,
    /// Why it was kicked, when not by a plain `kick`.
    pub kicked_for: Option<&'static str>,
}

pub struct State {
    pub home: PathBuf,
    pub bin_dir: Option<PathBuf>,
    pub gui: Option<PathBuf>,
    pub endpoint: quinn::Endpoint,
    /// What the connection to the relay runs on; a new one for each dial (`relay_link`).
    pub relay_endpoint: Mutex<Option<quinn::Endpoint>>,
    pub port: u16,
    pub cfg: Mutex<Config>,
    pub sessions: Mutex<(u64, BTreeMap<u64, Session>)>,
    /// `{"screen_recording","accessibility"}` as last checked.
    pub permissions: Mutex<Value>,
    /// An update was installed while both permissions were granted, and now one is missing (K23).
    pub perms_lost: Mutex<bool>,
    pub workers: Workers,
    pub changed: watch::Sender<u64>,
    /// 不锁屏: whether its child holds A awake right now.
    pub no_lock: crate::no_lock::NoLock,
    /// 有活在跑时不睡 (awake spec §2).
    #[cfg(feature = "full")]
    pub awake: crate::awake::Awake,
    pub cm: Mutex<Option<std::process::Child>>,
    pub log: Log,
    pub log_dir: PathBuf,
    #[cfg(feature = "full")]
    /// Every external program the updater runs (a FakeRunner in tests).
    pub runner: Arc<dyn rapp_update::Runner>,
    #[cfg(feature = "full")]
    pub update: Mutex<crate::update::UpdState>,
    #[cfg(feature = "full")]
    /// None: not running from a `.app`, so the updater is off.
    pub update_opts: Option<crate::UpdateOpts>,
    /// Set to true once a new version is in place; `main` then stops and exits 0.
    pub restart: watch::Sender<bool>,
    #[cfg(feature = "full")]
    /// The app lock's places (`Opts::applock`); None: never public, `wipe` is refused.
    pub applock: Option<rapp_applock::wipe::Places>,
    #[cfg(feature = "full")]
    /// Set by the IPC `wipe`; `main` then stops, wipes and exits.
    pub wipe: watch::Sender<bool>,
    /// This device's certificate and key (`device.crt` / `device.key`).
    pub identity: Arc<Identity>,
    /// The devices that may connect without a key (`paired.json`).
    pub paired: Paired,
    /// Wrong device passwords lately (device-password spec §5.2).
    pub tries: rapp_conn::Tries,
    /// The device connections let in, ended when the password changes (§5.3).
    pub conns: crate::conns::Conns,
    /// The relay connection's state: `"off" | "connecting" | "connected" | "error"` and the error text.
    pub relay: Mutex<(&'static str, Option<String>)>,
    /// Bumped each time `set_relay` saves; the relay connection restarts when it changes.
    pub relay_settings: watch::Sender<u64>,
    /// The access record of forwarded connections.
    pub forward_log: crate::forward_log::ForwardLog,
    /// The security event ledger (security patrol spec §7.2.1), `<home>/sec/`.
    pub sec_ledger: Arc<crate::sec::ledger::Ledger>,
    /// The ports this device shares (`shares.json`).
    pub shares: crate::shares::Shares,
    /// The KVM sessions of the shares (rapp-edge design §4): one per share, and what the last one found.
    pub kvm: rapp_ports::kvm::Device,
    /// The titles and notes the user gave this device's sessions (`labels.json`).
    pub labels: crate::labels::Labels,
    /// The local ports that carry to other devices' shares.
    pub maps: crate::maps::Maps,
    /// The share numbers other devices are seen to use.
    pub numbers: crate::numbers::Numbers,
    #[cfg(feature = "full")]
    /// Where the state services are (`state-sinks.json`, and this device's own).
    pub sinks: crate::sink::Sinks,
    #[cfg(feature = "full")]
    /// Sends this device's session states to the chosen state service.
    pub outbox: crate::outbox::Outbox,
    #[cfg(feature = "full")]
    /// The project records this device holds, sends to the chosen center service and pulled from it (`<local>/gather/`).
    pub gather: crate::gather::Gather,
    #[cfg(feature = "full")]
    /// The programs run beside this service (`services.json`): the state service.
    pub companions: crate::companion::Companions,
    #[cfg(feature = "full")]
    /// The copies of the center service's data this device takes (reliability spec §9).
    pub backups: crate::center_backup::Backups,
    /// This device's own shares, served on their numbers.
    pub own: crate::own::Own,
    /// The shared ports whose protocol was detected in this run (`sharing::settle`).
    pub probed: crate::probe::Probed,
    /// The forwards running now.
    pub forwards: crate::forward::Forwards,
    /// See `Opts::forward_priority`.
    pub forward_priority: i32,
    /// See `Opts::channels`.
    pub channels: bool,
    /// Gives forwards way on the relay connection while a session runs (spec 5.3).
    pub(crate) pacer: Arc<crate::pace::Pacer>,
    /// Sends requests to other devices (LAN first, then the relay).
    pub outbound: rapp_conn::dial::Outbound,
    /// What `pipe` does before and after each request to another device: held after two `unknown id`s, answered from
    /// a failure a moment ago, at most so many a minute, the same ones merged (hosts-probe spec §4).
    pub pipe_guard: crate::pipe_guard::Guard,
    /// What `hosts` asked each device, kept a while (hosts-probe spec §3).
    pub hosts_probe: crate::hosts_probe::Probes,
    /// This device's running name, and keeping it in the center service (`own_name`).
    pub own_name: crate::own_name::OwnName,
    /// The last remote use and the GUI's remote windows (what the auto-update waits out).
    pub activity: crate::activity::Activity,
    #[cfg(feature = "full")]
    /// The windows that take `rapp view`, and the views waiting for their answer (rapp-view spec §3).
    pub views: crate::view::Views,
    #[cfg(feature = "full")]
    /// The phones registered for push here, and which of them watch now (push spec).
    pub push: crate::push::Push,
    #[cfg(feature = "full")]
    /// The device-load history; None: sampling is off (see `Opts::load`).
    pub load: Option<Arc<crate::load::Load>>,
    #[cfg(feature = "full")]
    /// The components (components spec): 系统资源 and the ones after it, each switched on or off on this device.
    pub components: crate::components::Components<State>,
    #[cfg(feature = "full")]
    /// What the AI usage component shares with its requests; None: there is none (pre-login, most tests).
    pub ai_usage: Option<Arc<crate::ai_usage::Shared>>,
    /// Resident mode (`--resident system|user`, Windows and macOS system mode), omitted when unset.
    pub resident: Option<crate::supervise::Resident>,
    /// Pre-login desktop-only mode (`--prelogin`).
    pub prelogin: bool,
    /// Full pre-login policy (`occupied` flag) when running in `--prelogin` mode.
    pub prelogin_mode: Option<crate::prelogin::Prelogin>,
    /// Spawner used by `--prelogin` to launch console `rapp-host` workers via `spawn-host`.
    pub prelogin_spawner: Option<crate::prelogin::SharedHostSpawner>,
    /// macOS system mode: the last [`crate::system_checks`] result, `None` until the first.
    pub system_checks: Mutex<Option<Value>>,
    #[cfg(feature = "full")]
    /// The files programs in each terminal session handed over (`res-lists.json`).
    pub res: crate::res::Grants,
    #[cfg(feature = "full")]
    /// The previews of pictures and videos handed over here, made for other devices (`local/previews/`).
    pub previews: crate::res::preview::Previews,
    #[cfg(feature = "full")]
    /// The passes to the key vault given to other devices, and the one this device has (`auth/`).
    pub auth: crate::auth::Auth,
    /// The owner's `desktop:` follows the Mac's screen (macOS, `Service::start_with_screen`); None: it never does.
    pub screen: Option<Arc<crate::screen::Follow>>,
    #[cfg(feature = "full")]
    /// The documents that are looked at for other devices (实时文档).
    pub docs: Arc<crate::docs::Docs>,
    #[cfg(feature = "full")]
    /// The Host, while the Host component runs one (set by it, read by the AI usage component).
    pub host_now: Mutex<Option<crate::host::HostNow>>,
    #[cfg(feature = "full")]
    /// Whether the Host's program is down as `rapp host send` would say (reliability step 1 §7.7): the component writes it at
    /// every look, `host_health` reads it.
    pub host_down: std::sync::atomic::AtomicBool,
    #[cfg(feature = "full")]
    /// The way in to the Host component's run, for `host_act` (Host apply-now spec).
    pub host_ctl: crate::host::Ctl,
    #[cfg(feature = "full")]
    /// The last refusal of each that sends lines to the Host (`rapp host send --wait` asks again and again).
    pub host_tries: crate::host::send::Tries,
    #[cfg(feature = "full")]
    /// `rapp host send`'s lines that wait while somebody types in the Host's terminal (SF-261217-03); memory only.
    pub host_queue: crate::host::send::Queue,
    #[cfg(feature = "full")]
    /// The Host component's last maze view and when it was made, for `host_get` (host roles and maze, review 8).
    pub maze_view: Mutex<Option<(u64, serde_json::Value)>>,
    #[cfg(feature = "full")]
    /// What this device last wrote of its two bars to the center service, and its part in the 「有人在看」 signal
    /// (metric::now); memory only.
    pub metric_now: Mutex<crate::metric::now::Local>,
    #[cfg(feature = "full")]
    /// The home of the uid this service runs as, where the round table exports for phones (`chat::rt_export`); None: no
    /// export is read (pre-login, unit tests until one sets it).
    pub rt_home: Mutex<Option<PathBuf>>,
    #[cfg(feature = "full")]
    /// `rapp voice` (rapp-voice spec): the app that records, and the one recording now; memory only.
    pub voice: crate::voice::Hub,
    #[cfg(feature = "full")]
    /// What `chat_ls` keeps between calls, each piece read again in the background (chat-ls-fast); memory only.
    pub chat_board: crate::chat::Board,
    /// When this service started, in Unix seconds.
    pub started_at: u64,
}

/// A watch that never changes, for what the JetKVM build does not have (rapp-edge design §3.1): its sender lives on.
#[cfg(not(feature = "full"))]
pub(crate) fn never_changes() -> watch::Receiver<u64> {
    static NEVER: std::sync::OnceLock<watch::Sender<u64>> = std::sync::OnceLock::new();
    NEVER.get_or_init(|| watch::channel(0).0).subscribe()
}

/// Now, in Unix seconds.
pub(crate) fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl State {
    /// Viewing sessions that keep A unlocked (see `autolock::counted`).
    pub fn counted_sessions(&self) -> usize {
        self.sessions.lock().unwrap().1.values().filter(|s| crate::autolock::counted(&s.app, s.side)).count()
    }

    pub fn notify(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    /// The relay connection reports where it is; `error` is the latest failure text (it stays
    /// while `"connecting"` retries). Logged and announced only when it changes.
    pub fn set_relay_status(&self, status: &'static str, error: Option<String>) {
        let next = (status, error);
        if std::mem::replace(&mut *self.relay.lock().unwrap(), next.clone()) != next {
            let mut v = json!({"state": status});
            if let Some(e) = &next.1 {
                v["error"] = json!(e);
            }
            self.log.event(if status == "error" { Lvl::Warn } else { Lvl::Info }, "relay", v);
            self.notify();
        }
    }

    /// Stores a fresh permission check; subscribers hear about it only if it changed.
    pub fn set_permissions(&self, v: Value) {
        let changed = std::mem::replace(&mut *self.permissions.lock().unwrap(), v.clone()) != v;
        let all = v["screen_recording"] == true && v["accessibility"] == true;
        let cleared = all && std::mem::replace(&mut *self.perms_lost.lock().unwrap(), false);
        if changed || cleared {
            if changed {
                self.log.event(if all { Lvl::Info } else { Lvl::Warn }, "permissions", v);
            }
            self.notify();
        }
    }

    /// The new session's sid, its kick, and what wakes it when it is marked taken over. `follow`: it shows the Mac's
    /// screen, and is kicked when that changes.
    pub fn add_session(
        &self,
        peer: &Peer,
        (app, worker): (&str, &str),
        side: bool,
        follow: bool,
    ) -> (u64, Arc<Notify>, Arc<Notify>) {
        self.activity.touch();
        let (kick, taken_notify) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut s = self.sessions.lock().unwrap();
        s.0 += 1;
        let sid = s.0;
        let session = Session {
            peer: peer.clone(),
            app: app.to_string(),
            worker: worker.to_string(),
            side,
            since,
            kick: kick.clone(),
            taken: None,
            taken_notify: taken_notify.clone(),
            follow,
            kicked_for: None,
        };
        s.1.insert(sid, session);
        drop(s);
        self.notify();
        (sid, kick, taken_notify)
    }

    /// The worker keyed `worker` ended a session as taken over: marks the newest viewing session on it that is not
    /// the newest one (that is the one that took over) and not marked yet.
    pub fn mark_taken_over(&self, worker: &str, by: Option<String>) {
        let mut s = self.sessions.lock().unwrap();
        let older = s.1.values_mut().rev().filter(|s| s.worker == worker && !s.side).skip(1).find(|s| s.taken.is_none());
        if let Some(old) = older {
            old.taken = Some(by);
            old.taken_notify.notify_one();
        }
    }

    /// Whether the worker said `sid` was taken over, and by whom.
    pub fn taken_over(&self, sid: u64) -> Option<Option<String>> {
        self.sessions.lock().unwrap().1.get(&sid).and_then(|s| s.taken.clone())
    }

    /// False when the session was already ended (by `end_all` at stop).
    pub fn end_session(&self, sid: u64) -> bool {
        let found = self.sessions.lock().unwrap().1.remove(&sid).is_some();
        self.notify();
        found
    }

    /// Takes every open session (service stopping).
    pub fn end_all(&self) -> BTreeMap<u64, Session> {
        let all = std::mem::take(&mut self.sessions.lock().unwrap().1);
        self.notify();
        all
    }

    pub fn kick(&self, sid: u64) -> bool {
        let s = self.sessions.lock().unwrap();
        let found = s.1.get(&sid).map(|s| s.kick.notify_one()).is_some();
        drop(s);
        if found {
            self.log.event(Lvl::Info, "kick", json!({"sid": sid}));
        }
        found
    }

    /// Kicks session `sid`, ending it with `reason`.
    pub fn kick_for(&self, sid: u64, reason: &'static str) {
        let mut s = self.sessions.lock().unwrap();
        let Some(session) = s.1.get_mut(&sid) else { return };
        session.kicked_for = Some(reason);
        session.kick.notify_one();
        drop(s);
        self.log.event(Lvl::Info, "kick", json!({"sid": sid, "reason": reason}));
    }

    /// The sessions that follow the Mac's screen.
    pub fn following(&self) -> Vec<u64> {
        self.sessions.lock().unwrap().1.iter().filter(|(_, s)| s.follow).map(|(sid, _)| *sid).collect()
    }

    /// Why session `sid` was kicked, when `kick_for` gave a reason.
    pub fn kick_reason(&self, sid: u64) -> Option<&'static str> {
        self.sessions.lock().unwrap().1.get(&sid).and_then(|s| s.kicked_for)
    }

    /// The newest viewing session (not a side connection) on the worker keyed `worker` (`Session::worker`).
    pub fn session_for(&self, worker: &str) -> Option<u64> {
        self.live_session(worker).map(|(sid, _)| sid)
    }

    /// The newest viewing session (not a side connection) on the worker keyed `worker`, with its peer.
    pub fn live_session(&self, worker: &str) -> Option<(u64, Peer)> {
        let s = self.sessions.lock().unwrap();
        s.1.iter().rev().find(|(_, s)| s.worker == worker && !s.side).map(|(sid, s)| (*sid, s.peer.clone()))
    }

    /// A viewing session on the worker keyed `worker` started after `sid` (the newest one), if any.
    pub fn newer_session(&self, worker: &str, sid: u64) -> Option<Peer> {
        let s = self.sessions.lock().unwrap();
        s.1.range(sid + 1..).rev().find(|(_, s)| s.worker == worker && !s.side).map(|(_, s)| s.peer.clone())
    }

    /// Every worker with a viewing session (by its key), with the peer of its newest one.
    pub fn live_sessions(&self) -> BTreeMap<String, Peer> {
        let s = self.sessions.lock().unwrap();
        s.1.values().filter(|s| !s.side).map(|s| (s.worker.clone(), s.peer.clone())).collect()
    }

    /// This computer is marked public: no session from another device is let in. Read each time, never cached.
    pub fn is_public(&self) -> bool {
        // The JetKVM build has no app lock (rapp-edge design §3.1): never public.
        #[cfg(not(feature = "full"))]
        return false;
        #[cfg(feature = "full")]
        self.applock.as_ref().is_some_and(|p| rapp_applock::wipe::is_public(&p.marker_dir))
    }

    pub fn status(&self) -> Value {
        let cfg = self.cfg.lock().unwrap().clone();
        let sessions: Vec<Value> = self.sessions.lock().unwrap().1.iter()
            .map(|(sid, s)| json!({"sid":sid,"peer":s.peer.addr,"name":s.peer.name,"id":s.peer.id,"app":s.app,"path":s.peer.path,"since":s.since,"side":s.side}))
            .collect();
        let id = cfg.id.clone().unwrap_or_default();
        let (relay, relay_error) = self.relay.lock().unwrap().clone();
        let (relay_out, relay_out_error) = crate::relay_out::status(self);
        let has_key = cfg.key.as_deref().is_some_and(|k| k.parse::<Key>().is_ok());
        let lan_ids: Vec<String> =
            rapp_net::addr::local_ipv4s().into_iter().map(|ip| rapp_net::addr::at_address(&id, ip, self.port)).collect();
        // The JetKVM build never updates itself (rapp-edge design §3.1).
        #[cfg(feature = "full")]
        let (update, awake, components_unreadable) = (
            crate::update::status_json(self),
            json!({"held": self.awake.held(), "busy": self.awake.busy(), "failing": self.awake.failing()}),
            self.components.unreadable(),
        );
        #[cfg(not(feature = "full"))]
        let (update, awake, components_unreadable) = (Value::Null, json!({"held": false, "busy": 0, "failing": false}), json!(false));
        let mut out = json!({
            "ok": true, "id": cfg.id, "name": cfg.name, "password": cfg.password, "lan_ids": lan_ids,
            "port": self.port,
            "permissions": self.permissions.lock().unwrap().clone(),
            "capabilities": crate::workers::capabilities(self),
            "permissions_lost_after_update": *self.perms_lost.lock().unwrap(), "sessions": sessions,
            "log_dir": self.log_dir, "update": update,
            "relay_addr": cfg.relay, "has_key": has_key, "relay": relay, "relay_error": relay_error,
            "relay_out": relay_out, "relay_out_error": relay_out_error,
            "fp": self.identity.fp.to_string(), "auto_lock": cfg.auto_lock(),
            "no_lock": cfg.no_lock(), "no_lock_held": self.no_lock.held(),
            "awake": cfg.awake(), "awake_held": awake["held"], "awake_busy": awake["busy"],
            "awake_failing": awake["failing"],
            "paired_unreadable": self.paired.is_broken(),
            // 「需要你」: who came in on the device password lately (SF-261213-31 ①).
            "paired_new": self.paired.new_by_password(now_secs().saturating_sub(PAIRED_NEW_SECS)).iter()
                .map(|n| json!({"fp": n.fp.to_string(), "name": n.name, "id": n.id, "since": n.since}))
                .collect::<Vec<_>>(),
            "components_unreadable": components_unreadable,
            "public": self.is_public(),
        });
        if let Some(resident) = self.resident {
            out["resident"] = json!(resident.as_str());
        }
        if self.prelogin {
            out["prelogin"] = json!(true);
        }
        #[cfg(feature = "full")]
        crate::system_checks::insert(&mut out, self.resident, self.system_checks.lock().unwrap().as_ref());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_fields_carry_the_controllers_id_when_known() {
        let mut p = Peer { addr: "1.2.3.4:5".into(), name: Some("mini".into()), id: None, path: "lan", fp: None, guest: false };
        assert!(p.fields(json!({}))["id"].is_null());
        p.id = Some("234567890".into());
        assert_eq!(p.fields(json!({"app": "x"}))["id"], "234567890");
    }
}
