//! `host_profile` (Host profile spec 2026-12-10 §4.7): the Host's profile as `rapp host profile --json` prints it, with its
//! avatar, for a key-trusted device (`peer.rs`) and the local IPC (`ipc.rs`). Read from the Host's directory as the
//! Host component knows it; the name, when the profile has none, is the component's.

use super::HostNow;
use crate::forward::{admit, Caller};
use crate::sharing::By;
use crate::state::{Peer, State};
use anyhow::Result;
use chrono::{Local, NaiveDate};
use rapp_net::line::{err, write_json};
use rapp_patrol::{profile, summary, Config};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const ID: &str = "host";

/// How long the Host's files may take to read for one reply: its directory may sit on a disk that hangs.
pub(super) const READ_WAIT: Duration = Duration::from_secs(5);
/// The reply when they took longer.
pub(crate) const SLOW: &str = "读 Host 目录太慢，过一会儿再试";
/// [`SLOW`]'s code.
pub(crate) const SLOW_CODE: &str = "hset_slow";

/// The reply to `host_profile`; `have` is the avatar tag the asker has. The files are read on a thread of their own.
pub async fn reply(state: &State, have: Option<&str>) -> Value {
    let host = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (on, have) = (state.components.is_on(ID), have.map(String::from));
    within(READ_WAIT, move || {
        profile_of(on, host.as_ref(), have.as_deref(), Local::now().date_naive(), crate::state::unix_now())
    })
    .await
}

/// `f` off the async threads, or `SLOW` after `wait`.
async fn within(wait: Duration, f: impl FnOnce() -> Value + Send + 'static) -> Value {
    super::component::off_thread_for(wait, f).await.unwrap_or_else(slow)
}

/// The reply when the files took too long: `SLOW` and its code.
fn slow() -> Value {
    let mut v = err(SLOW);
    v["code"] = json!(SLOW_CODE);
    v["args"] = json!({});
    v
}

/// `component_off` while the component is off, `no data` before it started; else the profile with `"ok": true`, the
/// avatar's `data` (base64) only when `have` is not its tag.
fn profile_of(on: bool, host: Option<&HostNow>, have: Option<&str>, today: NaiveDate, now: u64) -> Value {
    if !on {
        return crate::components::off_reply(ID);
    }
    let Some(h) = host else { return err("no data") };
    let mut v = match summary::build(&h.dir, today, now, &h.name) {
        Ok(v) => v,
        Err(e) => return err(&e),
    };
    if v["avatar"]["tag"].as_str().is_some_and(|t| Some(t) != have) {
        // Read again for the bytes: build only says what is there.
        let p = Config::load(&h.dir).ok().and_then(|c| c.profile).unwrap_or_default();
        v["avatar"] = match profile::avatar(&h.dir, &p) {
            Ok(Some(a)) if Some(a.tag.as_str()) == have => json!({"tag": a.tag, "mime": a.mime}),
            Ok(Some(a)) => json!({"tag": a.tag, "mime": a.mime, "data": data_encoding::BASE64.encode(&a.bytes)}),
            _ => Value::Null,
        };
    }
    v["ok"] = json!(true);
    v
}

/// `host_profile` from another device: a key-trusted one only, as `ai_usage_tasks`.
pub async fn request(state: &Arc<State>, mut s: rapp_conn::Pipe, peer: &Peer, have: Option<&str>) -> Result<()> {
    let r = match admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
        Ok(_) => reply(state, have).await,
        Err(d) => {
            state.log.event(rapp_net::log::Lvl::Warn, "host_profile_refused", By::Remote(peer).fields(json!({"reason": d.as_str()})));
            err(d.as_str())
        }
    };
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_net::line::PROFILE_LINE;
    use rapp_patrol::profile::AVATAR_MAX;
    use std::path::PathBuf;

    fn host(dir: PathBuf) -> HostNow {
        HostNow { dir, name: "host".into(), program: String::new(), term: None }
    }

    #[test]
    fn host_profile_off_and_avatar_once() {
        let today = Local::now().date_naive();
        assert_eq!(profile_of(false, None, None, today, 0), crate::components::off_reply("host"));
        assert_eq!(profile_of(true, None, None, today, 0), err("no data"));
        let t = tempfile::tempdir().unwrap();
        let h = host(t.path().to_path_buf());
        assert_eq!(profile_of(true, Some(&h), None, today, 0), err(rapp_patrol::config::NO_CONFIG));
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        std::fs::write(t.path().join("a.png"), &png).unwrap();
        let cfg = serde_json::json!({"profile": {"avatar": "a.png"}});
        std::fs::write(t.path().join(rapp_patrol::config::FILE), cfg.to_string()).unwrap();
        let first = profile_of(true, Some(&h), None, today, 5);
        assert_eq!(first["ok"], true, "{first}");
        assert_eq!((first["name"].as_str(), first["at"].as_u64()), (Some("host"), Some(5)));
        let tag = first["avatar"]["tag"].as_str().unwrap().to_string();
        assert_eq!(first["avatar"]["mime"], "image/png");
        assert_eq!(data_encoding::BASE64.decode(first["avatar"]["data"].as_str().unwrap().as_bytes()).unwrap(), png);
        // Asked again with the tag it has: no data.
        let again = profile_of(true, Some(&h), Some(&tag), today, 5);
        assert_eq!(again["avatar"], serde_json::json!({"tag": tag, "mime": "image/png"}));
        // Another tag: the data again.
        assert!(profile_of(true, Some(&h), Some("0"), today, 5)["avatar"]["data"].is_string());
    }

    #[tokio::test]
    async fn a_slow_read_is_given_up() {
        assert_eq!(within(Duration::from_secs(5), || json!({"ok": true})).await, json!({"ok": true}));
        let slow = within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_millis(500));
            json!({"ok": true})
        });
        assert_eq!(slow.await, json!({"ok": false, "error": SLOW, "code": "hset_slow", "args": {}}));
    }

    #[test]
    fn a_profile_line_holds_the_largest_avatar() {
        assert!(PROFILE_LINE as u64 >= 4 * AVATAR_MAX / 3 + 64 * 1024);
    }
}
