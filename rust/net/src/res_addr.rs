//! The address of a file a terminal session handed over (session-resources spec §4.1).

const SCHEME: &str = "rapp://";

/// `rapp://<device>/<term, percent-encoded>/<path, each segment percent-encoded>`. `D:\a\b.md` is written `D:/a/b.md`.
pub fn format(device: &str, term: &str, path: &str) -> String {
    // What canonicalizing gives on Windows starts with `\\?\`.
    let win = path.strip_prefix(r"\\?\").unwrap_or(path);
    let drive = matches!(win.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic());
    let path = if drive { win.replace('\\', "/") } else { path.to_string() };
    let segments: Vec<String> = path.strip_prefix('/').unwrap_or(&path).split('/').map(encode).collect();
    format!("{SCHEME}{}/{}/{}", encode(device), encode(term), segments.join("/"))
}

/// `path` without what Windows puts before a local drive when it follows links (`\\?\C:\…`, from `fs::canonicalize`). A share
/// (`\\?\UNC\…`) and a device (`\\.\…`) keep it: without it they would be other paths.
pub fn plain_drive(path: &str) -> &str {
    if let Some(rest) = path.strip_prefix(r"\\?\") {
        if matches!(rest.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic()) {
            return rest;
        }
    }
    path
}

/// Device, term and path of an address; the path always starts with `/`.
pub fn parse(addr: &str) -> Option<(String, String, String)> {
    let (device, rest) = addr.strip_prefix(SCHEME)?.split_once('/')?;
    let (term, path) = rest.split_once('/')?;
    if device.is_empty() || term.is_empty() || path.is_empty() {
        return None;
    }
    Some((decode(device)?, decode(term)?, format!("/{}", decode(path)?)))
}

/// Everything but letters, digits and `- . _ ~ :` becomes `%XX`.
fn encode(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~:".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// `%XX` back to bytes; None for a `%` without two hex digits, or bytes that are not UTF-8.
pub fn decode(s: &str) -> Option<String> {
    let hex = |b: Option<u8>| b.and_then(|b| (b as char).to_digit(16));
    let mut out = Vec::with_capacity(s.len());
    let mut it = s.bytes();
    while let Some(b) = it.next() {
        out.push(if b == b'%' { (hex(it.next())? * 16 + hex(it.next())?) as u8 } else { b });
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_drive_loses_its_prefix() {
        assert_eq!(plain_drive(r"\\?\C:\Users\a.md"), r"C:\Users\a.md");
        assert_eq!(plain_drive(r"\\?\d:/a.md"), "d:/a.md");
        assert_eq!(plain_drive(r"\\?\UNC\server\share\a.md"), r"\\?\UNC\server\share\a.md");
        assert_eq!(plain_drive(r"\\.\pipe\x"), r"\\.\pipe\x");
        assert_eq!(plain_drive(r"\\?\C:"), r"\\?\C:");
        assert_eq!(plain_drive("/Users/a.md"), "/Users/a.md");
    }

    #[test]
    fn addr_round_trip() {
        for (device, term, path) in [
            ("250068177", "term:pty:主 机", "/Users/b/我的 文档/a b.md"),
            ("250068177", "term:pty:a/b", "/tmp/100% #1?.md"),
            ("250068177", "term:pty:a", "/tmp/back\\slash\n.md"),
        ] {
            let a = format(device, term, path);
            assert!(a.starts_with("rapp://250068177/term:pty:") && a.bytes().all(|b| b.is_ascii_graphic()), "{a}");
            assert_eq!(parse(&a), Some((device.into(), term.into(), path.into())), "{a}");
        }
        assert_eq!(format("1", "term:pty:a", "/tmp/a.md"), "rapp://1/term:pty:a/tmp/a.md");
    }

    #[test]
    fn what_is_not_an_address() {
        for bad in ["rapp://x", "rapp://x/t", "rapp://x/t/", "rapp:///t/p", "rapp://x//p", "http://a/b/c", "", "rapp://x/t/%zz", "rapp://x/t/%2", "rapp://x/t/%ff"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_windows_path_is_written_with_slashes() {
        for p in [r"D:\a b\b.md", r"\\?\D:\a b\b.md"] {
            let a = format("1", "t", p);
            assert_eq!(a, "rapp://1/t/D:/a%20b/b.md");
            assert_eq!(parse(&a).unwrap().2, "/D:/a b/b.md");
        }
    }
}
