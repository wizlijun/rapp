//! Local socket messages: one JSON object per line.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The only variable a `spawn-screen-host` may set in the host's environment (its token, so it is
/// not on the command line for `ps` to show).
pub const SCREEN_HOST_ENV: &[&str] = &["RAPP_TOKEN"];

/// One request per connection; `cmd` names it. `spawn-screen-host`: the owner's service asks the
/// hand of session `uid` (0 = the login window) for a capture-only host while it is on the screen;
/// `env` (only [`SCREEN_HOST_ENV`] names) is added to the host's environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum Request {
    Status,
    Hello,
    RegisterHand,
    SpawnHost { args: Vec<String> },
    SpawnScreenHost {
        uid: u32,
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
    },
    FetchUpdate {
        version: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<String>,
    },
    ApplyUpdate { version: String },
    Rollback,
    SetOwner { name: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Response {
    pub fn ok() -> Self {
        Response {
            ok: true,
            error: None,
            extra: Map::new(),
        }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Response {
            ok: false,
            error: Some(msg.into()),
            extra: Map::new(),
        }
    }
    pub fn with(mut self, key: &str, v: Value) -> Self {
        self.extra.insert(key.to_string(), v);
        self
    }
}

pub fn encode_line<T: Serialize>(v: &T) -> String {
    let mut s = serde_json::to_string(v).expect("serializable");
    s.push('\n');
    s
}

pub fn decode_line<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, serde_json::Error> {
    serde_json::from_str(line.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_host_roundtrip() {
        let r: Request = decode_line(r#"{"cmd":"spawn-host","args":["x"]}"#).unwrap();
        assert_eq!(
            r,
            Request::SpawnHost {
                args: vec!["x".into()]
            }
        );
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"cmd":"spawn-host","args":["x"]}"#
        );
    }

    #[test]
    fn spawn_screen_host_roundtrip() {
        let line = r#"{"cmd":"spawn-screen-host","uid":0,"args":["serve"]}"#;
        let r: Request = decode_line(line).unwrap();
        assert_eq!(
            r,
            Request::SpawnScreenHost {
                uid: 0,
                args: vec!["serve".into()],
                env: BTreeMap::new(),
            }
        );
        assert_eq!(serde_json::to_string(&r).unwrap(), line);
        let line = r#"{"cmd":"spawn-screen-host","uid":502,"args":["serve"],"env":{"RAPP_TOKEN":"t"}}"#;
        let r: Request = decode_line(line).unwrap();
        assert_eq!(
            r,
            Request::SpawnScreenHost {
                uid: 502,
                args: vec!["serve".into()],
                env: BTreeMap::from([("RAPP_TOKEN".into(), "t".into())]),
            }
        );
        assert_eq!(serde_json::to_string(&r).unwrap(), line);
    }

    #[test]
    fn unit_variants_and_names() {
        assert_eq!(
            decode_line::<Request>(r#"{"cmd":"register-hand"}"#).unwrap(),
            Request::RegisterHand
        );
        assert_eq!(
            decode_line::<Request>(r#"{"cmd":"fetch-update","version":"1.2"}"#).unwrap(),
            Request::FetchUpdate {
                version: "1.2".into(),
                proxy: None,
            }
        );
        assert_eq!(
            decode_line::<Request>(r#"{"cmd":"fetch-update","version":"1.2","proxy":"socks5://127.0.0.1:1080"}"#).unwrap(),
            Request::FetchUpdate {
                version: "1.2".into(),
                proxy: Some("socks5://127.0.0.1:1080".into()),
            }
        );
        assert!(decode_line::<Request>(r#"{"cmd":"nope"}"#).is_err());
    }

    #[test]
    fn response_flatten_roundtrip() {
        let r = Response::ok().with("owner", Value::from("bruce"));
        let line = encode_line(&r);
        assert!(line.ends_with('\n'));
        assert_eq!(line.trim_end(), r#"{"ok":true,"owner":"bruce"}"#);
        assert_eq!(decode_line::<Response>(&line).unwrap(), r);
        let e = Response::err("denied");
        assert_eq!(decode_line::<Response>(&encode_line(&e)).unwrap(), e);
    }
}
