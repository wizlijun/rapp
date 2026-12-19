//! The app lock's commands for the GUI (app-lock spec): `lock_*` and `wipe`. The rules and the wiping are
//! `rapp-applock`'s; this is the hub's JSON around them. The password is read from the command and used; it is
//! never logged and never in an `error` event.
//!
//! A hub that owns access (the app on a phone: no service process) wipes by itself, in `lock_check`'s fifth wrong
//! password on a public device and in `wipe`. On a PC a service runs and must not be deleted under: the GUI hands
//! that over to `rapp wipe --yes`, and `lock_check` only says `wipe`.

use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_applock::said::{codes, texts};
use rapp_applock::wipe::{self, Places};
use rapp_applock::{pin, Checked, Lock, Owner, PinError, Said, State, Status};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

/// The app compares this text (gui/lib/app_lock/first_run.dart): keep it as it is.
const NO_ID: &str = "这台还没有设备 ID";
/// Code of [`NO_ID`].
const NO_ID_CODE: &str = "lock_no_id";
/// A device with the public mark (a wiped public computer) is set up as public again; only the password changes that.
const STAYS_PUBLIC: &str = "这台是公共电脑，先设密码，再在设置里改";
/// Code of [`STAYS_PUBLIC`].
const STAYS_PUBLIC_CODE: &str = "lock_stays_public";
/// `lock_setup` where a lock is set already (a broken record too).
const ALREADY_SET: &str = "锁已经设过了";
/// Code of [`ALREADY_SET`].
const ALREADY_SET_CODE: &str = "lock_already_set";

/// [text] as an error the app says by [code] (the `error` event carries it, lib.rs).
fn said(code: &'static str, text: &str) -> anyhow::Error {
    Said::new(code, text).into()
}

/// The code of a reminder the rules give (`warn`), for `warn_code`; null for none.
fn warn_code(w: Option<&str>) -> Value {
    match w {
        Some(pin::SHORT_PIN) => json!(pin::SHORT_PIN_CODE),
        _ => Value::Null,
    }
}

/// `warn` with `warn_code` and `warn_args` next to it (i18n spec §2.3).
fn put_warn(ev: &mut Value, w: Option<&str>) {
    ev["warn"] = json!(w);
    let code = warn_code(w);
    ev["warn_args"] = if code.is_null() {
        Value::Null
    } else {
        json!({})
    };
    ev["warn_code"] = code;
}

/// This hub's hold on `<home>/hub.lock` for its whole run. One it cannot take (another hub holds it) is only logged.
pub(crate) fn hold_running(
    home: &Path,
    log: &rapp_net::log::Log,
) -> Option<rapp_applock::hublock::Held> {
    match rapp_applock::hublock::hold(home) {
        Ok(h) => Some(h),
        Err(e) => {
            log.event(
                rapp_net::log::Lvl::Warn,
                "hub_lock",
                json!({"error": e.to_string()}),
            );
            None
        }
    }
}

/// The device ID the lock is tied to: `id` in `<local>/service.json`.
fn device_id(local: &Path) -> Option<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(local.join("service.json")).ok()?).ok()?;
    match &v["id"] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn owner_name(o: Option<Owner>) -> Value {
    match o {
        Some(Owner::Mine) => json!("mine"),
        Some(Owner::Public) => json!("public"),
        Some(Owner::Skipped) => json!("skipped"),
        None => Value::Null,
    }
}

fn state_name(s: State) -> &'static str {
    match s {
        State::None => "none",
        State::Skipped => "skipped",
        State::Locked => "locked",
        State::Waiting => "waiting",
        State::Broken => "broken",
    }
}

/// `wipe_needed`: a public device that was in use when it last ended without its wipe (killed, crashed): the GUI
/// wipes before anything else ([`public_at_start`]).
fn lock_event(s: &Status, hub: &Hub) -> Value {
    json!({
        "event": "lock", "warn": Value::Null, "state": state_name(s.state), "owner": owner_name(s.owner), "fails": s.fails,
        "wait_secs": s.wait_secs, "lock_after_secs": s.lock_after_secs, "idle_after_secs": s.idle_after_secs, "quick": s.quick, "public": hub.public(),
        "wipe_needed": hub.wipe_needed,
    })
}

/// At hub start, on a public device: true when the last run ended without wiping (its in-use mark is still there);
/// otherwise this run marks itself in use, and only a wipe takes the mark away.
pub(crate) fn public_at_start(marker_dir: &Path, log: &rapp_net::log::Log) -> bool {
    if !wipe::is_public(marker_dir) {
        return false;
    }
    if wipe::in_use(marker_dir) {
        log.event(rapp_net::log::Lvl::Info, "wipe_needed", json!({}));
        return true;
    }
    if let Err(e) = wipe::mark_in_use(marker_dir) {
        log.event(
            rapp_net::log::Lvl::Warn,
            "in_use_mark",
            json!({"error": format!("{e:#}")}),
        );
    }
    false
}

fn checked_event(c: Checked) -> Value {
    let mut ev = json!({"event": "lock_checked", "wiped": false});
    match c {
        Checked::Open => ev["result"] = json!("open"),
        Checked::Wrong { left_before_wait } => {
            ev["result"] = json!("wrong");
            ev["left"] = json!(left_before_wait);
        }
        Checked::Waiting { secs } => {
            ev["result"] = json!("waiting");
            ev["wait_secs"] = json!(secs);
        }
        Checked::Wipe => ev["result"] = json!("wipe"),
        Checked::Broken => ev["result"] = json!("broken"),
        Checked::NotAllowed => ev["result"] = json!("not_allowed"),
    }
    ev
}

/// A password that breaks the rules, in the words the GUI matches on; else the reminder the rules give, if any.
fn rules(pin: &str) -> Result<Option<&'static str>> {
    match rapp_applock::check_rules(pin) {
        Ok(w) => Ok(w),
        Err(PinError::TooShort) => bail!("too short"),
        Err(PinError::TooLong) => bail!("too long"),
    }
}

fn owner_of(v: &Value) -> Result<Owner> {
    match v.get("owner").and_then(Value::as_str) {
        Some("mine") => Ok(Owner::Mine),
        Some("public") => Ok(Owner::Public),
        Some("skipped") => Ok(Owner::Skipped),
        _ => bail!("bad owner"),
    }
}

impl Hub {
    fn places(&self) -> Places {
        let home = self.at_home().0;
        Places {
            data_root: home
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home.clone()),
            marker_dir: self.marker_dir.clone(),
            // No log dir given (tests): a place that is not there.
            log_dir: self
                .log_dir
                .clone()
                .unwrap_or_else(|| self.marker_dir.join("no-logs")),
            // An app with no service has no older place to migrate from.
            legacy_dir: self.marker_dir.join("no-legacy"),
        }
    }

    /// The public mark; on also marks this run in use (ending without a wipe is then caught at the next start).
    fn set_public(&self, on: bool) -> Result<()> {
        wipe::set_public(&self.marker_dir, on)?;
        if on {
            self.keep_in_use();
        }
        Ok(())
    }

    /// This run's in-use mark, written whenever the device is seen to be public and the mark is not this run's (it
    /// was made public from the command line while the app ran, say). Not while a stale mark waits for its wipe.
    fn keep_in_use(&self) {
        if self.wipe_needed
            || !wipe::is_public(&self.marker_dir)
            || wipe::mark_is_ours(&self.marker_dir)
        {
            return;
        }
        if let Err(e) = wipe::mark_in_use(&self.marker_dir) {
            self.log.event(
                rapp_net::log::Lvl::Warn,
                "in_use_mark",
                json!({"error": format!("{e:#}")}),
            );
        }
    }

    fn public(&self) -> bool {
        wipe::is_public(&self.marker_dir)
    }
}

/// The lock of this device. Without a device ID there is none to check against: that is an error, except where
/// nothing is locked (then `Lock` never looks at it).
fn lock_of(hub: &Hub) -> Result<Lock> {
    let local = hub.at_home().0;
    match device_id(&local) {
        Some(id) => Ok(Lock::new(&local, &id)),
        None => {
            let none = Lock::new(&local, "");
            if matches!(none.status().state, State::None | State::Skipped) {
                Ok(none)
            } else {
                Err(said(NO_ID_CODE, NO_ID))
            }
        }
    }
}

/// The wipe a hub that owns the device does itself; what was left (empty: done).
async fn wipe_here(hub: &Arc<Hub>) -> Result<Vec<Said>> {
    let places = hub.places();
    // Said before: the wipe may take the log with it.
    hub.log
        .event(rapp_net::log::Lvl::Info, "wipe_start", json!({}));
    let left = tokio::task::spawn_blocking(move || wipe::run_said(&places))
        .await
        .context("wipe")?;
    hub.log.event(
        rapp_net::log::Lvl::Info,
        "wiped",
        json!({"left": left.len()}),
    );
    Ok(left)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.context("lock")
}

/// What a check came to: on a hub that owns the device, a `Wipe` is done here.
async fn checked(hub: &Arc<Hub>, c: Checked) -> Result<Value> {
    let mut ev = checked_event(c);
    if c == Checked::Wipe && hub.owns_access {
        let left = wipe_here(hub).await?;
        ev["wiped"] = json!(left.is_empty());
        ev["failed"] = json!(texts(&left));
        ev["failed_codes"] = codes(&left);
    }
    Ok(ev)
}

pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Option<Value>> {
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .with_context(|| format!("missing {k}"))
    };
    let b = |k: &str| {
        v.get(k)
            .and_then(Value::as_bool)
            .with_context(|| format!("missing {k}"))
    };
    let home = hub.at_home().0;
    // Every lock command looks at the public mark again (not `wipe`: it takes the in-use mark away for good).
    if cmd != "wipe" {
        hub.keep_in_use();
    }
    match cmd {
        "lock_status" => {
            let st = blocking(move || Lock::new(&home, "").status()).await?;
            Ok(Some(lock_event(&st, hub)))
        }
        "lock_setup" => {
            let owner = owner_of(v)?;
            let pin = v.get("pin").and_then(Value::as_str).map(str::to_string);
            let warn = match &pin {
                Some(p) => rules(p)?,
                None => None,
            };
            // Only where nothing is set: a lock that is there (a broken record too) is changed with its password, or wiped.
            let before = {
                let home = home.clone();
                blocking(move || Lock::new(&home, "").status()).await?
            };
            if !matches!(before.state, State::None | State::Skipped) {
                return Err(said(ALREADY_SET_CODE, ALREADY_SET));
            }
            let was_public = hub.public();
            // The public mark is the one truth (it outlives a wipe): leaving it takes the password, in `lock_owner`.
            if was_public && owner != Owner::Public {
                return Err(said(STAYS_PUBLIC_CODE, STAYS_PUBLIC));
            }
            let id = device_id(&home).ok_or_else(|| said(NO_ID_CODE, NO_ID))?;
            let lock = Lock::new(&home, &id);
            // Public on: the mark first, so a failure leaves the device refusing visitors, not unmarked.
            if owner == Owner::Public {
                hub.set_public(true)?;
            }
            let saved = blocking(move || lock.setup(owner, pin.as_deref())).await?;
            if let Err(e) = saved {
                if owner == Owner::Public && !was_public {
                    let _ = hub.set_public(false);
                }
                return Err(e);
            }
            let st = lock_of(hub)?.status();
            let mut ev = lock_event(&st, hub);
            put_warn(&mut ev, warn);
            Ok(Some(ev))
        }
        "lock_check" | "lock_quick_passed" => {
            let lock = lock_of(hub)?;
            let c = if cmd == "lock_check" {
                let pin = s("pin")?.to_string();
                blocking(move || lock.check(&pin)).await?
            } else {
                blocking(move || lock.quick_passed()).await?
            };
            Ok(Some(checked(hub, c).await?))
        }
        "lock_change" | "lock_off" | "lock_owner" | "lock_quick" => {
            let lock = lock_of(hub)?;
            let mut warn = None;
            // A wrong password counts as on the lock screen: `wipe` is the fifth on a public device (the GUI wipes).
            let c: Checked = match cmd {
                "lock_change" => {
                    let (old, new) = (s("old")?.to_string(), s("new")?.to_string());
                    warn = rules(&new)?;
                    blocking(move || lock.change(&old, &new)).await??
                }
                "lock_off" => {
                    let pin = s("pin")?.to_string();
                    let c = blocking(move || lock.off(&pin)).await??;
                    // A device without a lock is nobody's public machine; the record is saved first.
                    if c == Checked::Open {
                        hub.set_public(false)?;
                    }
                    c
                }
                "lock_owner" => {
                    let (owner, pin) = (owner_of(v)?, s("pin")?.to_string());
                    let was_public = hub.public();
                    // Public on: the mark first (fail safe); put back if the record did not change. Off: the record first.
                    if owner == Owner::Public {
                        hub.set_public(true)?;
                    }
                    let saved = blocking(move || lock.set_owner(owner, &pin)).await?;
                    let ok = matches!(saved, Ok(Checked::Open));
                    if owner == Owner::Public && !ok && !was_public {
                        let _ = hub.set_public(false);
                    }
                    let c = saved?;
                    if ok && owner != Owner::Public {
                        hub.set_public(false)?;
                    }
                    c
                }
                _ => {
                    let (on, pin) = (b("on")?, s("pin")?.to_string());
                    blocking(move || lock.set_quick(on, &pin)).await??
                }
            };
            let st = lock_of(hub)?.status();
            // The new status rides in the answer, so a request is answered by exactly one line.
            let (ok, wipe_now) = (c == Checked::Open, c == Checked::Wipe);
            let mut ev = json!({"event": "lock_done", "ok": ok, "wipe": wipe_now, "status": lock_event(&st, hub)});
            put_warn(&mut ev, warn);
            Ok(Some(ev))
        }
        "wipe" => {
            if !hub.owns_access {
                bail!("wipe goes through rapp wipe");
            }
            let left = wipe_here(hub).await?;
            Ok(Some(
                json!({"event": "wiped", "failed": texts(&left), "failed_codes": codes(&left)}),
            ))
        }
        _ => bail!("unknown cmd"),
    }
}
