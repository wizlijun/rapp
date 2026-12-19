//! One JSON object per line on the `rapp-svc` local pipe (plan C Task 7).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Status,
    Start,
    Stop,
    Restart,
    ClaimOwner,
    Helper {
        pipe: String,
    },
    SpawnHost {
        args: Vec<String>,
    },
    SpawnTerm {
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        background: bool,
    },
    Sas,
    Reattach,
    FetchUpdate {
        version: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<String>,
    },
    ApplyUpdate {
        version: String,
        #[serde(default)]
        confirm: bool,
    },
    Rollback,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Status {
    pub mode: Mode,
    pub owner: Option<String>,
    pub running: bool,
    pub pid: Option<u32>,
    pub restarts: u32,
    pub prelogin: bool,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<Update>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_url: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Update {
    pub version: String,
    pub phase: Phase,
    pub progress: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// `error` as codes for the app (i18n spec §2.3): `[{code, args}]`; absent when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_codes: Option<Vec<rapp_update::said::Part>>,
    #[serde(default)]
    pub needs_confirm: bool,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Fetching,
    Ready,
    Switching,
    Failed,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Fetching => "fetching",
            Phase::Ready => "ready",
            Phase::Switching => "switching",
            Phase::Failed => "failed",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    System,
    User,
}

/// One struct, not an enum: `{"ok":true}`, `{"ok":true,<status fields>}`,
/// `{"ok":false,"error":"…"}`, and `{"ok":true,"spawned":{…}}`. Absent fields are omitted.
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Default)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, flatten, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawned: Option<Spawned>,
}

/// Handle values are valid in the requester's process (duplicated into it by `rapp-svc`).
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Spawned {
    pub pid: u32,
    pub process: u64,
    pub stdin: u64,
    pub stdout: u64,
    pub stderr: u64,
}

impl Request {
    /// Short operation name for single-line audit logs (spec §13.3).
    pub fn op_name(&self) -> &'static str {
        match self {
            Request::Status => "status",
            Request::Start => "start",
            Request::Stop => "stop",
            Request::Restart => "restart",
            Request::ClaimOwner => "claim-owner",
            Request::Helper { .. } => "helper",
            Request::SpawnHost { .. } => "spawn-host",
            Request::SpawnTerm { .. } => "spawn-term",
            Request::Sas => "sas",
            Request::Reattach => "reattach",
            Request::FetchUpdate { .. } => "fetch-update",
            Request::ApplyUpdate { .. } => "apply-update",
            Request::Rollback => "rollback",
        }
    }
}

impl Response {
    pub fn ok() -> Self {
        Self { ok: true, ..Default::default() }
    }

    pub fn status(s: Status) -> Self {
        Self { ok: true, status: Some(s), ..Default::default() }
    }

    pub fn err(text: &str) -> Self {
        Self { ok: false, error: Some(text.to_string()), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proto_round_trip() {
        let cases = vec![
            (Request::Status, r#"{"op":"status"}"#),
            (Request::Start, r#"{"op":"start"}"#),
            (Request::Stop, r#"{"op":"stop"}"#),
            (Request::Restart, r#"{"op":"restart"}"#),
            (Request::ClaimOwner, r#"{"op":"claim-owner"}"#),
            (Request::Helper { pipe: r"\\.\pipe\h".into() }, r#"{"op":"helper","pipe":"\\\\.\\pipe\\h"}"#),
            (Request::SpawnHost { args: vec!["serve".into()] }, r#"{"op":"spawn-host","args":["serve"]}"#),
            (
                Request::SpawnTerm { args: vec!["run".into()], cwd: None, background: false },
                r#"{"op":"spawn-term","args":["run"]}"#,
            ),
            (
                Request::SpawnTerm { args: vec!["run".into()], cwd: Some(r"C:\work".into()), background: false },
                r#"{"op":"spawn-term","args":["run"],"cwd":"C:\\work"}"#,
            ),
            (
                Request::SpawnTerm { args: vec!["run".into()], cwd: None, background: true },
                r#"{"op":"spawn-term","args":["run"],"background":true}"#,
            ),
            (Request::Sas, r#"{"op":"sas"}"#),
            (Request::Reattach, r#"{"op":"reattach"}"#),
            (
                Request::FetchUpdate { version: "0.16.3".into(), proxy: None },
                r#"{"op":"fetch-update","version":"0.16.3"}"#,
            ),
            (
                Request::FetchUpdate {
                    version: "0.16.3".into(),
                    proxy: Some("socks5://127.0.0.1:1080".into()),
                },
                r#"{"op":"fetch-update","version":"0.16.3","proxy":"socks5://127.0.0.1:1080"}"#,
            ),
            (
                Request::ApplyUpdate { version: "0.16.3".into(), confirm: false },
                r#"{"op":"apply-update","version":"0.16.3","confirm":false}"#,
            ),
            (
                Request::ApplyUpdate { version: "0.16.3".into(), confirm: true },
                r#"{"op":"apply-update","version":"0.16.3","confirm":true}"#,
            ),
            (Request::Rollback, r#"{"op":"rollback"}"#),
        ];
        for (req, expected_json) in cases {
            let line = serde_json::to_string(&req).unwrap();
            assert_eq!(line, expected_json);
            let back: Request = serde_json::from_str(&line).unwrap();
            assert_eq!(back, req);
        }
        // confirm defaults to false when omitted
        let parsed: Request = serde_json::from_str(r#"{"op":"apply-update","version":"0.16.3"}"#).unwrap();
        assert_eq!(parsed, Request::ApplyUpdate { version: "0.16.3".into(), confirm: false });
    }

    #[test]
    fn response_round_trip() {
        let ok_line = serde_json::to_string(&Response::ok()).unwrap();
        assert_eq!(ok_line, r#"{"ok":true}"#);
        assert_eq!(serde_json::from_str::<Response>(&ok_line).unwrap(), Response::ok());

        let err_line = serde_json::to_string(&Response::err("not supported")).unwrap();
        assert_eq!(err_line, r#"{"ok":false,"error":"not supported"}"#);
        assert_eq!(serde_json::from_str::<Response>(&err_line).unwrap(), Response::err("not supported"));

        let st = Status {
            mode: Mode::User,
            owner: Some("S-1-5-21-100".into()),
            running: true,
            pid: Some(42),
            restarts: 2,
            prelogin: false,
            version: "0.15.74".into(),
            update: None,
            previous: None,
            update_url: None,
        };
        let st_resp = Response::status(st.clone());
        let st_val: serde_json::Value = serde_json::to_value(&st_resp).unwrap();
        assert_eq!(st_val["ok"], true);
        assert_eq!(st_val["mode"], "user");
        assert_eq!(st_val["running"], true);
        assert_eq!(st_val["pid"], 42);
        assert_eq!(st_val["restarts"], 2);
        assert_eq!(st_val["prelogin"], false);
        assert_eq!(st_val["version"], "0.15.74");
        assert!(st_val.get("status").is_none(), "status fields must be flattened beside ok");
        assert_eq!(serde_json::from_value::<Response>(st_val).unwrap(), st_resp);

        let spawned = Response {
            ok: true,
            spawned: Some(Spawned { pid: 7, process: 1, stdin: 2, stdout: 3, stderr: 4 }),
            ..Default::default()
        };
        let sp_line = serde_json::to_string(&spawned).unwrap();
        assert_eq!(sp_line, r#"{"ok":true,"spawned":{"pid":7,"process":1,"stdin":2,"stdout":3,"stderr":4}}"#);
        assert_eq!(serde_json::from_str::<Response>(&sp_line).unwrap(), spawned);

        // Unknown extra keys are ignored when parsing forward-compatible responses.
        let extra: Response = serde_json::from_str(r#"{"ok":true,"future_field":"ignored"}"#).unwrap();
        assert_eq!(extra, Response::ok());
    }

    #[test]
    fn unknown_op_is_an_error_not_a_panic() {
        let err = serde_json::from_str::<Request>(r#"{"op":"totally-unknown"}"#);
        assert!(err.is_err());
    }

    #[test]
    fn apply_update_json_without_confirm_still_parses() {
        let parsed: Request =
            serde_json::from_str(r#"{"op":"apply-update","version":"0.16.3"}"#).unwrap();
        assert_eq!(
            parsed,
            Request::ApplyUpdate {
                version: "0.16.3".into(),
                confirm: false
            }
        );
    }

    #[test]
    fn status_carries_update_progress() {
        let st = Status {
            mode: Mode::System,
            owner: Some("S-1-5-21-100".into()),
            running: true,
            pid: Some(99),
            restarts: 0,
            prelogin: false,
            version: "0.15.74".into(),
            update: Some(Update {
                version: "0.16.0".into(),
                phase: Phase::Fetching,
                progress: 42,
                error: None,
                error_codes: None,
                needs_confirm: false,
            }),
            previous: Some("0.15.73".into()),
            update_url: Some("https://mirror.example/latest.json".into()),
        };
        let resp = Response::status(st.clone());
        let json = serde_json::to_string(&resp).unwrap();
        let val: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(val["update"]["phase"], "fetching");
        assert_eq!(val["update"]["progress"], 42);
        assert_eq!(val["previous"], "0.15.73");
        assert_eq!(val["update_url"], "https://mirror.example/latest.json");
        assert_eq!(serde_json::from_str::<Response>(&json).unwrap(), resp);

        // Older status answers without update/previous/update_url still parse cleanly.
        let legacy = r#"{"ok":true,"mode":"user","owner":null,"running":true,"pid":1,"restarts":0,"prelogin":false,"version":"0.15.74"}"#;
        let parsed: Response = serde_json::from_str(legacy).unwrap();
        assert!(parsed.ok);
        let s = parsed.status.unwrap();
        assert_eq!(s.update, None);
        assert_eq!(s.previous, None);
        assert_eq!(s.update_url, None);
    }

    #[test]
    fn a_failed_update_carries_its_codes() {
        let u = crate::update::taken_back("0.16.1".into());
        let val = serde_json::to_value(&u).unwrap();
        assert_eq!(val["error"], "新版本没能启动，已回到上一版");
        assert_eq!(val["error_codes"], serde_json::json!([{"code": "upd_take_over_failed", "args": {}}]));
        assert_eq!(serde_json::from_value::<Update>(val).unwrap(), u);
        // An older rapp-svc sends no codes; a newer service still reads it.
        let old: Update = serde_json::from_str(r#"{"version":"0.16.1","phase":"failed","progress":0,"error":"x"}"#).unwrap();
        assert_eq!(old.error_codes, None);
    }
}
