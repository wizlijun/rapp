//! macOS system mode: `rapp-service` updates through `rapp-daemon` (design §8), the way the
//! Windows service goes through `rapp-svc` (`update_win.rs`).
//!
//! Blocking, like `PipeSwitcher`: the updater calls it from `spawn_blocking` (and `status` from
//! the report path, where one local round trip is cheap).

use crate::daemon_link::request;
use crate::{SvcUpdate, Switcher};
use rapp_svc_macos::proto::{Request, Response};
use rapp_svc_macos::update::MANUAL_INSTALL;
use rapp_update::said;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

/// What the update screen says when the new version is signed by someone else.
pub const MANUAL_INSTALL_TEXT: &str = "新版本的签名和现在的不一样，请从 release 页面手动安装";
// Its code for the app is `manual_install`, the daemon's own code (`MANUAL_INSTALL`).
const STATUS_WAIT: Duration = Duration::from_secs(3);
const FETCH_WAIT: Duration = Duration::from_secs(10);
/// apply / rollback answer after the swap (signature check of the whole bundle included).
const SWAP_WAIT: Duration = Duration::from_secs(120);

pub struct SocketSwitcher {
    sock: PathBuf,
}

impl SocketSwitcher {
    pub fn new() -> Self {
        Self::at(rapp_svc_macos::paths::sock_path())
    }

    pub fn at(sock: PathBuf) -> Self {
        SocketSwitcher { sock }
    }

    fn call(&self, req: &Request, wait: Duration, what: &str) -> Result<(), String> {
        let resp = request(&self.sock, req, wait)?;
        if resp.ok {
            Ok(())
        } else {
            Err(error_text(&resp)
                .unwrap_or_else(|| said::say("upd_cmd_failed", json!({"what": what}), format!("{what} 失败"))))
        }
    }
}

impl Default for SocketSwitcher {
    fn default() -> Self {
        Self::new()
    }
}

fn manual_install(code: Option<&Value>) -> bool {
    code.and_then(Value::as_str) == Some(MANUAL_INSTALL)
}

/// The words for a manual install, with their code.
fn manual_install_text() -> String {
    said::say(MANUAL_INSTALL, json!({}), MANUAL_INSTALL_TEXT)
}

/// The daemon's words, remembered with the codes it sent beside them (`error_codes`).
fn heard(error: Option<&str>, codes: Option<&Value>) -> Option<String> {
    let e = error?;
    said::note(e, said::from_json(codes));
    Some(e.to_string())
}

fn error_text(resp: &Response) -> Option<String> {
    if manual_install(resp.extra.get("code")) {
        return Some(manual_install_text());
    }
    heard(resp.error.as_deref(), resp.extra.get("error_codes"))
}

/// The daemon's phases, as the `'static` names the updater matches on.
fn phase(s: &str) -> &'static str {
    match s {
        "fetching" => "fetching",
        "ready" => "ready",
        "switching" => "switching",
        "failed" => "failed",
        _ => "unknown",
    }
}

fn parse_update(u: &Value) -> Option<(String, &'static str, u8, Option<String>, bool)> {
    let version = u.get("version")?.as_str()?.to_string();
    let ph = phase(u.get("phase")?.as_str()?);
    let progress = u
        .get("progress")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(100) as u8;
    let error = if manual_install(u.get("code")) {
        Some(manual_install_text())
    } else {
        heard(u.get("error").and_then(Value::as_str), u.get("error_codes"))
    };
    // A different signer is refused outright, never offered for confirmation.
    Some((version, ph, progress, error, false))
}

impl Switcher for SocketSwitcher {
    fn name(&self) -> &'static str {
        "rapp-daemon"
    }

    fn feed(&self) -> (&'static str, &'static str) {
        (rapp_update::DEFAULT_URL, rapp_update::MACOS_PLATFORM)
    }

    /// Only fetches and swaps; the service reads its own bundle, ps and ioreg as in user mode.
    fn runs_the_app(&self) -> bool {
        false
    }

    fn status(&self) -> Option<SvcUpdate> {
        let resp = request(&self.sock, &Request::Status, STATUS_WAIT).ok()?;
        if !resp.ok {
            return None;
        }
        let x = &resp.extra;
        let s = |k: &str| x.get(k).and_then(Value::as_str).map(String::from);
        Some(SvcUpdate {
            update: x.get("update").and_then(parse_update),
            previous: s("previous"),
            update_url: s("update_url"),
            version: s("version")?,
        })
    }

    fn fetch(&self, version: &str) -> Result<(), String> {
        self.fetch_with_proxy(version, None)
    }

    fn fetch_with_proxy(&self, version: &str, proxy: Option<&str>) -> Result<(), String> {
        let req = Request::FetchUpdate {
            version: version.to_string(),
            proxy: proxy.map(String::from),
        };
        self.call(&req, FETCH_WAIT, "fetch-update")
    }

    /// `confirm` is not sent: the daemon never swaps in a version signed by someone else.
    fn apply(&self, version: &str, _confirm: bool) -> Result<(), String> {
        let req = Request::ApplyUpdate {
            version: version.to_string(),
        };
        self.call(&req, SWAP_WAIT, "apply-update")
    }

    fn rollback(&self) -> Result<(), String> {
        self.call(&Request::Rollback, SWAP_WAIT, "rollback")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    /// Answers one connection per entry: checks the request line, then writes the reply line.
    fn fake_daemon(
        sock: &std::path::Path,
        script: Vec<(&'static str, String)>,
    ) -> std::thread::JoinHandle<()> {
        let l = UnixListener::bind(sock).unwrap();
        std::thread::spawn(move || {
            for (want, reply) in script {
                let (s, _) = l.accept().unwrap();
                let mut r = BufReader::new(s);
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                assert_eq!(line.trim_end(), want);
                r.get_mut()
                    .write_all(format!("{reply}\n").as_bytes())
                    .unwrap();
            }
        })
    }

    #[test]
    fn socket_switcher_status_parses() {
        let d = tempfile::tempdir().unwrap();
        let sock = d.path().join("d.sock");
        let status = |update: serde_json::Value| {
            serde_json::json!({
                "ok": true, "version": "0.15.94", "owner": null, "data_root": null,
                "data_readable": false, "prelogin": {"running": false, "pid": null, "occupied": false},
                "hand": false, "owner_online": true,
                "update": update, "previous": "0.15.90", "update_url": "https://x/latest.json",
            })
            .to_string()
        };
        let t = fake_daemon(
            &sock,
            vec![
                (
                    r#"{"cmd":"status"}"#,
                    status(serde_json::json!({"version":"9.9.9","phase":"fetching","progress":42})),
                ),
                (
                    r#"{"cmd":"status"}"#,
                    status(
                        serde_json::json!({"version":"9.9.9","phase":"failed","progress":0,
                        "error":"signer changed","code":"manual_install"}),
                    ),
                ),
                (r#"{"cmd":"status"}"#, status(serde_json::Value::Null)),
                (
                    r#"{"cmd":"fetch-update","version":"9.9.9"}"#,
                    r#"{"ok":true}"#.into(),
                ),
                (
                    r#"{"cmd":"apply-update","version":"9.9.9"}"#,
                    r#"{"ok":false,"error":"signer changed","code":"manual_install"}"#.into(),
                ),
                (
                    r#"{"cmd":"rollback"}"#,
                    r#"{"ok":false,"error":"测试：daemon 说的话","error_codes":[{"code":"upd_test_daemon","args":{"x":"1"}}]}"#.into(),
                ),
            ],
        );
        let sw = SocketSwitcher::at(sock.clone());
        assert!(!sw.runs_the_app());
        assert_eq!(
            sw.feed(),
            (rapp_update::DEFAULT_URL, rapp_update::MACOS_PLATFORM)
        );
        assert_eq!(sw.name(), "rapp-daemon");
        let base = |update| SvcUpdate {
            update,
            previous: Some("0.15.90".into()),
            update_url: Some("https://x/latest.json".into()),
            version: "0.15.94".into(),
        };
        assert_eq!(
            sw.status(),
            Some(base(Some(("9.9.9".into(), "fetching", 42, None, false))))
        );
        assert_eq!(
            sw.status(),
            Some(base(Some((
                "9.9.9".into(),
                "failed",
                0,
                Some(MANUAL_INSTALL_TEXT.into()),
                false
            ))))
        );
        assert_eq!(sw.status(), Some(base(None)));
        assert_eq!(sw.fetch("9.9.9"), Ok(()));
        assert_eq!(
            sw.apply("9.9.9", true),
            Err(MANUAL_INSTALL_TEXT.to_string())
        );
        assert_eq!(sw.rollback(), Err("测试：daemon 说的话".to_string()));
        // The daemon's codes are remembered beside its words, for the status's `error_codes`.
        assert_eq!(
            said::codes_json("测试：daemon 说的话"),
            Some(json!([{"code": "upd_test_daemon", "args": {"x": "1"}}]))
        );
        assert_eq!(said::codes_json(MANUAL_INSTALL_TEXT), Some(json!([{"code": "manual_install", "args": {}}])));
        t.join().unwrap();
        // No daemon: no status, and an error rather than a hang.
        let gone = SocketSwitcher::at(d.path().join("none.sock"));
        assert_eq!(gone.status(), None);
        assert!(gone.fetch("9.9.9").is_err());
    }
}
