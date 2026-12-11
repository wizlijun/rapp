//! Address names of pages, as NoteMD makes them and the Worker takes them.

use rand::Rng;

const BASE62: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// `<date>-<ASCII stem, at most 40>-<tail>`. A stem with no ASCII letter or digit (a Chinese name) gives
/// `untitled-<8 hex of FNV-1a-64 of the file name>`. A name that begins with a date keeps that date.
pub fn slug(file_name: &str, today: &str, tail: &str) -> String {
    let stem = file_name.rsplit_once('.').map_or(file_name, |s| s.0).to_lowercase();
    let (date, rest) = split_date(&stem).unwrap_or((today, stem.as_str()));
    let mut ascii = String::new();
    for c in rest.chars() {
        if c.is_ascii_alphanumeric() {
            ascii.push(c);
        } else if !ascii.ends_with('-') && !ascii.is_empty() {
            ascii.push('-');
        }
    }
    ascii.truncate(40);
    let ascii = ascii.trim_end_matches('-');
    if ascii.is_empty() {
        format!("{date}-untitled-{:08x}-{tail}", fnv1a(file_name.as_bytes()) >> 32)
    } else {
        format!("{date}-{ascii}-{tail}")
    }
}

fn split_date(s: &str) -> Option<(&str, &str)> {
    let b = s.as_bytes();
    let shape = b.len() >= 10
        && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
        && (b.len() == 10 || b[10] == b'-');
    shape.then(|| (&s[..10], s.get(11..).unwrap_or("")))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3))
}

/// Three base62 characters, drawn without bias (bytes from 248 up are thrown away).
pub fn tail(rng: &mut impl Rng) -> String {
    let mut out = String::new();
    while out.len() < 3 {
        let b: u8 = rng.random();
        if b < 248 {
            out.push(BASE62[usize::from(b) % 62] as char);
        }
    }
    out
}

/// 32 lowercase hex from 16 random bytes.
pub fn edit_token(rng: &mut impl Rng) -> String {
    let b: [u8; 16] = rng.random();
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The Worker's `^\d{4}-\d{2}-\d{2}-[a-z0-9-]{1,50}(?:-[a-zA-Z0-9]{2,4})?$`: what the names made here are checked by.
#[cfg(test)]
pub fn valid(slug: &str) -> bool {
    let b = slug.as_bytes();
    if b.len() < 12 || b.get(10) != Some(&b'-') || !slug.is_char_boundary(10) || !slug.is_char_boundary(11) {
        return false;
    }
    if split_date(&slug[..10]).is_none() {
        return false;
    }
    let rest = &slug[11..];
    let body = |s: &str| (1..=50).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    if body(rest) {
        return true;
    }
    rest.rsplit_once('-')
        .is_some_and(|(h, t)| body(h) && (2..=4).contains(&t.len()) && t.bytes().all(|c| c.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_follow_notemd_and_the_worker() {
        assert_eq!(slug("My Report_v2.md", "2026-12-11", "aB3"), "2026-12-11-my-report-v2-aB3");
        assert_eq!(slug("2026-01-02-notes.md", "2026-12-11", "x1y"), "2026-01-02-notes-x1y");
        let cn = slug("周报.md", "2026-12-11", "Zz9");
        assert!(cn.starts_with("2026-12-11-untitled-") && cn.ends_with("-Zz9"), "{cn}");
        assert_eq!(cn, "2026-12-11-untitled-a57cdec2-Zz9", "NoteMD's FNV-1a-64, first 8 hex, of the name's UTF-8 bytes");
        assert_eq!(cn.len(), "2026-12-11-untitled-".len() + 8 + 4);
        assert_eq!(cn, slug("周报.md", "2026-12-11", "Zz9"), "the same name gives the same slug");
        let long = slug(&format!("{}.md", "a".repeat(80)), "2026-12-11", "abc");
        for s in [&cn, &long, &slug("--.md", "2026-12-11", "q1w"), &slug("2026-01-02.md", "2026-12-11", "q1w")] {
            assert!(valid(s), "{s}");
        }
        assert!(!valid("2026-12-11-a-aB3-2"), "NoteMD's -2 retry is refused by the Worker");
        assert!(!valid("2026-12-11-") && !valid("x") && !valid("2026-12-11-周"));
        assert!(!valid("2026-12-1周x") && !valid("2026-12-1周xyz") && !valid("周周周周周周周周周周周周"));
        let t = edit_token(&mut rand::rng());
        assert!(t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit()));
        let t = tail(&mut rand::rng());
        assert!(t.len() == 3 && t.bytes().all(|b| b.is_ascii_alphanumeric()));
    }
}
