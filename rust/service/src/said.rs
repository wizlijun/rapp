//! Words for the app in its language (i18n spec §2.3): [`Coded`] and [`Said`], used by the components, the Host's
//! settings, labels and the other service replies. Their own module, so that the JetKVM build (rapp-edge design §3.1),
//! which has neither components nor a Host, still has them for labels.

use rapp_net::line::err;
use serde_json::{json, Value};

/// Words the app says in its own language (i18n spec §2.3): `code` is an English word that never changes with the
/// language, `args` (an object, maybe empty) fills in its blanks. The service's Chinese stays next to it, for an app
/// that does not know the code and for the CLI.
#[derive(Debug, Clone, PartialEq)]
pub struct Coded {
    pub code: String,
    pub args: Value,
}

impl Coded {
    pub fn new(code: impl Into<String>, args: Value) -> Coded {
        let args = if args.is_object() { args } else { json!({}) };
        Coded { code: code.into(), args }
    }

    /// `{"code":…,"args":{…}}`.
    pub fn json(&self) -> Value {
        json!({"code": self.code, "args": self.args})
    }

    /// A list of them as sent: `[{"code":…,"args":{…}},…]`.
    pub fn list(all: &[Coded]) -> Value {
        Value::Array(all.iter().map(Coded::json).collect())
    }
}

/// Words for the app (i18n spec §2.3): the Chinese `say`, and the code that says it in the app's language when there
/// is one (words from elsewhere, `rapp_patrol`'s, have none yet). It reads as its words (`Deref`, `Display`, equal
/// to the same words), as `Why` does: the code only says them again. Used by the other service replies too (diag,
/// labels, AI usage, the center service).
#[derive(Debug, Clone)]
pub struct Said {
    pub say: String,
    pub code: Option<Coded>,
}

impl Said {
    pub fn coded(code: &str, args: Value, say: impl Into<String>) -> Said {
        Said { say: say.into(), code: Some(Coded::new(code, args)) }
    }

    /// `{"ok":false,"error":say,"code":…,"args":{…}}` (no `code` without one).
    pub fn err(&self) -> Value {
        let mut v = err(&self.say);
        if let Some(c) = &self.code {
            (v["code"], v["args"]) = (json!(c.code), c.args.clone());
        }
        v
    }

    /// `field` = the words into `v`, `<field>_code` / `<field>_args` beside them.
    pub fn put(&self, v: &mut Value, field: &str) {
        v[field] = json!(self.say);
        if let Some(c) = &self.code {
            v[format!("{field}_code")] = json!(c.code);
            v[format!("{field}_args")] = c.args.clone();
        }
    }
}

impl PartialEq for Said {
    fn eq(&self, o: &Said) -> bool {
        self.say == o.say
    }
}

impl PartialEq<&str> for Said {
    fn eq(&self, o: &&str) -> bool {
        self.say == *o
    }
}

impl PartialEq<String> for Said {
    fn eq(&self, o: &String) -> bool {
        self.say == *o
    }
}

impl std::ops::Deref for Said {
    type Target = str;
    fn deref(&self) -> &str {
        &self.say
    }
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.say)
    }
}

impl From<String> for Said {
    fn from(say: String) -> Said {
        Said { say, code: None }
    }
}

impl From<&str> for Said {
    fn from(say: &str) -> Said {
        Said { say: say.into(), code: None }
    }
}
