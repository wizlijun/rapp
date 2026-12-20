//! Words for a person, with a code the app says them by in its own language (i18n spec §2.3). The Chinese stays
//! the text (the command line and older apps show it); `code` and `args` ride next to it.

use serde_json::{json, Value};

/// An error or a wipe's leftover: its Chinese, and the code (with the blanks to fill in) the app translates.
/// Shown as the Chinese.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub code: &'static str,
    /// A JSON object; empty when the words have no blanks.
    pub args: Value,
    pub text: String,
}

impl Said {
    pub fn new(code: &'static str, text: impl Into<String>) -> Self {
        Self::with(code, json!({}), text)
    }

    pub fn with(code: &'static str, args: Value, text: impl Into<String>) -> Self {
        Self {
            code,
            args,
            text: text.into(),
        }
    }

    /// `{"code":…,"args":…}`, one part of a `…_codes` list.
    pub fn coded(&self) -> Value {
        json!({"code": self.code, "args": self.args})
    }
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Said {}

/// The texts of [list], in order.
pub fn texts(list: &[Said]) -> Vec<String> {
    list.iter().map(|s| s.text.clone()).collect()
}

/// [list] as a `…_codes` list.
pub fn codes(list: &[Said]) -> Value {
    Value::Array(list.iter().map(Said::coded).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_shows_its_chinese_and_keeps_its_code() {
        let e: anyhow::Error = Said::with(
            "wipe_marker_broken",
            json!({"path": "/x"}),
            "清除记录 /x 损坏，没法接着清",
        )
        .into();
        assert_eq!(format!("{e:#}"), "清除记录 /x 损坏，没法接着清");
        let s = e.downcast_ref::<Said>().unwrap();
        assert_eq!(
            s.coded(),
            json!({"code": "wipe_marker_broken", "args": {"path": "/x"}})
        );
    }
}
