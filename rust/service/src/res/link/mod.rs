//! 分享外链 on the device that has the file (spec 2026-12-11-rapp-share-link): which files can be linked (`kind`), the
//! address names of pages (`slug`) and what was uploaded before (`records`).

pub mod fake;
pub mod kind;
pub mod page;
pub mod records;
pub mod slug;
pub mod worker;

use rapp_net::line::err;
use serde_json::{json, Value};

/// Why a link could not be made. `word` is what goes over the wire as `error`.
#[derive(Debug)]
pub enum Fail {
    /// The kind of file cannot be linked.
    Kind,
    /// The named file is over the Worker's limit.
    TooBig(String),
    BadKey,
    NotWorker,
    NoWorker,
    WorkerFailed,
    BadSettings,
    /// A ready error reply of the file layer (`res::local::open` fails with JSON).
    Res(Value),
}

impl Fail {
    pub fn word(&self) -> &str {
        match self {
            Fail::Kind => "unsupported kind",
            Fail::TooBig(_) => "too big",
            Fail::BadKey => "bad key",
            Fail::NotWorker => "not a worker",
            Fail::NoWorker => "no worker",
            Fail::WorkerFailed => "worker failed",
            Fail::BadSettings => "bad settings",
            Fail::Res(v) => v["error"].as_str().unwrap_or("failed"),
        }
    }

    pub fn reply(&self) -> Value {
        match self {
            Fail::Res(v) => v.clone(),
            Fail::TooBig(name) => {
                let mut v = err(self.word());
                v["name"] = json!(name);
                v
            }
            _ => err(self.word()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_speak_in_words() {
        assert_eq!(Fail::Kind.reply(), json!({"ok": false, "error": "unsupported kind"}));
        assert_eq!(Fail::TooBig("a.mp4".into()).reply(), json!({"ok": false, "error": "too big", "name": "a.mp4"}));
        let res = Fail::Res(err("gone"));
        assert_eq!((res.word(), res.reply()), ("gone", err("gone")));
    }
}
