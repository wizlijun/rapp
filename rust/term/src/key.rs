//! A session's key: ten digits of Unix seconds, `T` for a text terminal or `G` for a streamed app, and two characters
//! that count the sessions of that second, `00` to `ZZ` (`1796734500T0A`). Sorted as text, keys are in the order they were
//! given. A terminal of an older version has 16 lowercase hex characters, and keeps them. Anybody can guess a key: it is
//! never a credential.

/// The last second that ten digits hold.
const MAX_SECS: u64 = 9_999_999_999;
/// How many sessions of one kind a second has keys for.
const PER_SEC: u32 = 36 * 36;

/// The second, the kind and the number of a key in the new format.
fn parts(key: &str) -> Option<(u64, u8, u32)> {
    let b = key.as_bytes();
    let good = b.len() == 13
        && b[..10].iter().all(u8::is_ascii_digit)
        && matches!(b[10], b'T' | b'G')
        && b[11..].iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase());
    if !good {
        return None;
    }
    Some((key[..10].parse().ok()?, b[10], u32::from_str_radix(&key[11..], 36).ok()?))
}

/// Whether `key` is one, new or old. Guards file names against `../x`.
pub fn ok(key: &str) -> bool {
    parts(key).is_some() || key.len() == 16 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The key a person wrote in a command, in either case and perhaps with `term:pty:` before it. Only one in the new format.
pub fn typed(s: &str) -> Option<String> {
    let key = s.strip_prefix("term:pty:").unwrap_or(s).to_ascii_uppercase();
    parts(&key).is_some().then_some(key)
}

/// The key a person wrote, as [`typed`], or one in the old format.
pub fn named(s: &str) -> Option<String> {
    typed(s).or_else(|| Some(s.strip_prefix("term:pty:").unwrap_or(s)).filter(|k| ok(k)).map(Into::into))
}

/// The session id `id` a person wrote, as it is stored and compared: a new key after `term:pty:` in capitals, anything else as
/// it is.
pub fn stored_id(id: &str) -> String {
    match typed(id) {
        Some(key) if id.starts_with("term:pty:") => format!("term:pty:{key}"),
        _ => id.into(),
    }
}

/// The next terminal's key after `last`, at the second `now`. It sorts behind `last` even when the clock went back since.
/// A `last` that is no new key, or that nothing can follow, is none.
pub fn after(last: Option<&str>, now: u64) -> String {
    let now = now.min(MAX_SECS);
    let next = last.and_then(parts).map(|(secs, kind, n)| match kind {
        // `G` sorts before `T`.
        b'G' => (secs, 0),
        _ if n + 1 < PER_SEC => (secs, n + 1),
        _ => (secs + 1, 0),
    });
    let (secs, n) = next.filter(|(secs, _)| (now..=MAX_SECS).contains(secs)).unwrap_or((now, 0));
    let digit = |d: u32| char::from(b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[d as usize]);
    format!("{secs:010}T{}{}", digit(n / 36), digit(n % 36))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_formats_are_keys() {
        for k in ["1796734500T00", "1796734500GZZ", "0123456789abcdef"] {
            assert!(ok(k), "{k}");
        }
        for k in [
            "1796734500t00", "1796734500X00", "1796734500T0z", "1796734500T+1", "179673450AT00", "1796734500T0", "1796734500T000",
            "0123456789ABCDEF", "0123456789abcde", "", "../x", "../../../../x", "1796734500T/.", "１796734500T0",
        ] {
            assert!(!ok(k), "{k}");
        }
    }

    #[test]
    fn a_typed_key_is_taken_in_either_case() {
        for k in ["term:pty:1796734500t0a", "1796734500t0a", "1796734500T0A", "term:pty:1796734500T0A"] {
            assert_eq!(typed(k).as_deref(), Some("1796734500T0A"), "{k}");
        }
        assert_eq!(typed("1796734500gzz").as_deref(), Some("1796734500GZZ"));
        // An old key has one way to be written, and is not this function's.
        for k in ["0123456789abcdef", "term:pty:0123456789abcdef", "term:pty@h:1796734500T0A", "term:1796734500T0A", "work", "../x", ""] {
            assert_eq!(typed(k), None, "{k}");
        }
    }

    #[test]
    fn a_named_key_may_be_an_old_one() {
        for (s, key) in [("term:pty:1796734500t0a", "1796734500T0A"), ("0123456789abcdef", "0123456789abcdef"), ("term:pty:0123456789abcdef", "0123456789abcdef")] {
            assert_eq!(named(s).as_deref(), Some(key), "{s}");
        }
        for s in ["0123456789ABCDEF", "term:pty@h:0123456789abcdef", "term:pty:work", "work", "../x", ""] {
            assert_eq!(named(s), None, "{s}");
        }
    }

    #[test]
    fn only_a_new_key_in_an_id_is_put_in_capitals() {
        assert_eq!(stored_id("term:pty:1796734500t0a"), "term:pty:1796734500T0A");
        for id in ["term:pty:1796734500T0A", "term:pty:0123456789abcdef", "term:pty:work", "1796734500t0a", "term:pty@h:1796734500t0a", "term:pty:term:pty:1796734500t0a", ""] {
            assert_eq!(stored_id(id), id);
        }
    }

    #[test]
    fn after_goes_up() {
        const NOW: u64 = 1_796_734_500;
        assert_eq!(after(None, NOW), "1796734500T00");
        for (last, next) in [
            ("1796734499T07", "1796734500T00"),
            ("1796734500T09", "1796734500T0A"),
            ("1796734500T0Z", "1796734500T10"),
            ("1796734500TZZ", "1796734501T00"),
            // An app's come before the terminals' of the same second.
            ("1796734500GZZ", "1796734500T00"),
            // The clock went back by an hour.
            ("1796738100T05", "1796738100T06"),
        ] {
            assert_eq!(after(Some(last), NOW), next, "{last}");
            assert!(next > last);
        }
        for bad in ["", "1796738100t05", "0123456789abcdef", "9999999999TZZ"] {
            assert_eq!(after(Some(bad), NOW), "1796734500T00", "{bad}");
        }
        let mut keys = vec![after(None, NOW)];
        while keys.len() < 3000 {
            keys.push(after(keys.last().map(String::as_str), NOW));
        }
        assert!(keys.iter().all(|k| ok(k)) && keys.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes()));
        assert_eq!(keys[2999], "1796734502TBB");
    }
}
