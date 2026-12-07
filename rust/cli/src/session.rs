//! `<会话>` on the command line: `[<设备>/]<编号或名字>`.

/// A session, of this device without `device`.
#[derive(Debug, PartialEq)]
pub struct Session {
    pub device: Option<String>,
    /// Its id (`term:…`) or its name.
    pub term: String,
}

/// What starts with `term:` is an id as a whole; else a device ends at the first `/`.
pub fn parse(s: &str) -> Result<Session, String> {
    let (device, term) = match s.split_once('/') {
        Some((d, t)) if !s.starts_with("term:") => (Some(d), t),
        _ => (None, s),
    };
    if term.is_empty() || device.is_some_and(str::is_empty) {
        return Err("会话要写成 [<设备>/]<编号或名字>".into());
    }
    Ok(Session { device: device.map(Into::into), term: term.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_forms() {
        let s = |device: Option<&str>, term: &str| Ok(Session { device: device.map(Into::into), term: term.into() });
        for (text, want) in [
            ("w", s(None, "w")),
            ("我的 终端", s(None, "我的 终端")),
            ("term:pty:00000000000000aa", s(None, "term:pty:00000000000000aa")),
            ("term:pty:a/b", s(None, "term:pty:a/b")),
            ("mini/w", s(Some("mini"), "w")),
            ("123456789/term:pty:00000000000000aa", s(Some("123456789"), "term:pty:00000000000000aa")),
            ("mini/a/b", s(Some("mini"), "a/b")),
        ] {
            assert_eq!(parse(text), want, "{text}");
        }
        for bad in ["", "/", "/w", "mini/"] {
            assert_eq!(parse(bad).unwrap_err(), "会话要写成 [<设备>/]<编号或名字>", "{bad:?}");
        }
    }
}
