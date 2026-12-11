//! Which files can be made into a link, by extension (any case), and the Worker's limits.

use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Markdown,
    Html,
    /// `ext` is the one the Worker takes (`jpeg` is `jpg`).
    Media { mime: &'static str, ext: &'static str },
}

/// Pictures and videos: extension, MIME type, the Worker's extension. `linkKinds` in `gui/lib/view/share_link.dart`
/// follows this list, and the other way round.
pub const MEDIA: &[(&str, &str, &str)] = &[
    ("jpg", "image/jpeg", "jpg"),
    ("jpeg", "image/jpeg", "jpg"),
    ("png", "image/png", "png"),
    ("gif", "image/gif", "gif"),
    ("webp", "image/webp", "webp"),
    ("svg", "image/svg+xml", "svg"),
    ("avif", "image/avif", "avif"),
    ("heic", "image/heic", "heic"),
    ("heif", "image/heif", "heif"),
    ("mp4", "video/mp4", "mp4"),
    ("webm", "video/webm", "webm"),
    ("mov", "video/quicktime", "mov"),
];

/// The most a page may be (bytes of HTML).
pub const MAX_PAGE: u64 = 25 << 20;
/// The most a picture or video may be.
pub const MAX_MEDIA: u64 = 50 << 20;

pub fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" => Some(Kind::Markdown),
        "html" | "htm" => Some(Kind::Html),
        _ => MEDIA.iter().find(|m| m.0 == ext).map(|m| Kind::Media { mime: m.1, ext: m.2 }),
    }
}

/// How long the Worker keeps it: 0 days is forever (100 years).
pub fn ttl_secs(days: u16) -> u64 {
    if days == 0 {
        3_153_600_000
    } else {
        u64::from(days) * 86_400
    }
}

/// When it ends, in ms since the epoch; `None` for forever.
pub fn expires_at(days: u16, now_ms: u64) -> Option<u64> {
    (days != 0).then(|| now_ms + u64::from(days) * 86_400_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_extension() {
        assert!(matches!(kind_of(Path::new("/a/B.MD")), Some(Kind::Markdown)));
        assert!(matches!(kind_of(Path::new("/a/x.htm")), Some(Kind::Html)));
        assert!(matches!(kind_of(Path::new("/a/x.MOV")), Some(Kind::Media { mime: "video/quicktime", ext: "mov" })));
        assert!(matches!(kind_of(Path::new("/a/x.jpeg")), Some(Kind::Media { mime: "image/jpeg", ext: "jpg" })));
        for no in ["/a/x.pdf", "/a/x.zip", "/a/md", "/a/x.md.txt"] {
            assert!(kind_of(Path::new(no)).is_none(), "{no}");
        }
        assert_eq!((ttl_secs(0), ttl_secs(30)), (3_153_600_000, 2_592_000));
        assert_eq!((expires_at(7, 1_000), expires_at(0, 1)), (Some(1_000 + 604_800_000), None));
    }

    /// Like there.rs's `the_list_is_the_app_s`: `const linkKinds = {…}` in gui/lib/view/share_link.dart is md, markdown,
    /// html, htm and the extensions of MEDIA, in this order.
    #[test]
    #[ignore = "until gui/lib/view/share_link.dart exists (Task 11)"]
    fn the_kinds_are_the_app_s() {
        let dart = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../gui/lib/view/share_link.dart")).unwrap();
        let list = dart.split_once("const linkKinds = {").unwrap().1.split_once('}').unwrap().0;
        let mut want = vec!["md", "markdown", "html", "htm"];
        want.extend(MEDIA.iter().map(|m| m.0));
        assert_eq!(list.split('\'').skip(1).step_by(2).collect::<Vec<_>>(), want);
    }
}
