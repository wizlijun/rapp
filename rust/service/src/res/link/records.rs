//! What was linked before, kept on this device in `<data>/local/share-links.json` (mode 0600: it holds edit tokens), so
//! the same file linked again overwrites its page and a picture that went up is not sent twice.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Records {
    #[serde(default = "one")]
    v: u32,
    #[serde(default)]
    pages: BTreeMap<String, Page>,
    #[serde(default)]
    media: BTreeMap<String, Media>,
}

fn one() -> u32 {
    1
}

impl Default for Records {
    fn default() -> Self {
        Records { v: 1, pages: BTreeMap::new(), media: BTreeMap::new() }
    }
}

#[derive(Serialize, Deserialize, PartialEq, Clone)]
pub struct Page {
    pub base: String,
    pub slug: String,
    pub token: String,
    pub url: String,
    pub expires_at: Option<u64>,
}

#[derive(Serialize, Deserialize, PartialEq, Clone)]
pub struct Media {
    pub base: String,
    pub id: String,
    pub ext: String,
    pub token: String,
    pub url: String,
    pub expires_at: Option<u64>,
    pub size: u64,
    pub mtime: u64,
}

impl fmt::Debug for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Page")
            .field("base", &self.base)
            .field("slug", &self.slug)
            .field("url", &self.url)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Media {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Media")
            .field("base", &self.base)
            .field("id", &self.id)
            .field("ext", &self.ext)
            .field("url", &self.url)
            .field("expires_at", &self.expires_at)
            .field("size", &self.size)
            .field("mtime", &self.mtime)
            .finish_non_exhaustive()
    }
}

pub fn file_in(data: &Path) -> PathBuf {
    data.join("local").join("share-links.json")
}

fn key(file: &Path) -> String {
    file.to_string_lossy().into_owned()
}

/// Missing, unreadable or of another version: empty.
pub fn load(path: &Path) -> Records {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Records>(&b).ok())
        .filter(|r| r.v == 1)
        .unwrap_or_default()
}

impl Records {
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(&tmp)?;
        f.write_all(&serde_json::to_vec(self).map_err(std::io::Error::other)?)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    }

    /// The page of `file` made for the Worker at `base`.
    pub fn page(&self, file: &Path, base: &str) -> Option<&Page> {
        self.pages.get(&key(file)).filter(|p| p.base == base)
    }

    /// The upload of `file` if it is the same Worker and the same file and it lasts as long as wanted (`until`; `None`
    /// is forever, which only a forever upload satisfies).
    pub fn media(&self, file: &Path, base: &str, size: u64, mtime: u64, until: Option<u64>) -> Option<&Media> {
        self.media.get(&key(file)).filter(|m| {
            m.base == base
                && m.size == size
                && m.mtime == mtime
                && match (m.expires_at, until) {
                    (None, _) => true,
                    (Some(have), Some(want)) => have >= want,
                    (Some(_), None) => false,
                }
        })
    }

    pub fn put_page(&mut self, file: &Path, page: Page) {
        self.pages.insert(key(file), page);
    }

    pub fn put_media(&mut self, file: &Path, media: Media) {
        self.media.insert(key(file), media);
    }

    pub fn forget_page(&mut self, file: &Path) {
        self.pages.remove(&key(file));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(base: &str) -> Page {
        Page { base: base.into(), slug: "2026-12-11-a-abc".into(), token: "SECRETTOKEN".into(), url: "https://w/a".into(), expires_at: None }
    }

    fn media(until: Option<u64>) -> Media {
        Media { base: "https://w".into(), id: "x".into(), ext: "png".into(), token: "t".into(), url: "https://w/f/x.png".into(), expires_at: until, size: 5, mtime: 7 }
    }

    #[test]
    fn records_round_trip_and_are_reused_by_the_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_in(dir.path());
        assert_eq!(load(&path), Records::default());
        let (md, png) = (Path::new("/n/a.md"), Path::new("/n/a.png"));
        let mut r = Records::default();
        r.put_page(md, page("https://w"));
        r.put_media(png, media(Some(100)));
        r.save(&path).unwrap();
        let back = load(&path);
        assert_eq!(back, r);
        assert!(back.page(md, "https://w").is_some());
        assert!(back.page(md, "https://other").is_none());
        assert!(back.page(Path::new("/n/b.md"), "https://w").is_none());
        assert!(back.media(png, "https://w", 5, 7, Some(100)).is_some());
        assert!(back.media(png, "https://w", 5, 7, Some(50)).is_some());
        assert!(back.media(png, "https://w", 5, 7, Some(101)).is_none(), "it ends too soon");
        assert!(back.media(png, "https://w", 5, 7, None).is_none(), "forever needs a forever upload");
        assert!(back.media(png, "https://w", 6, 7, Some(1)).is_none());
        assert!(back.media(png, "https://w", 5, 8, Some(1)).is_none());
        assert!(back.media(png, "https://other", 5, 7, Some(1)).is_none());
        let mut f = back;
        f.put_media(png, media(None));
        assert!(f.media(png, "https://w", 5, 7, None).is_some());
        f.forget_page(md);
        assert!(f.page(md, "https://w").is_none());
        assert!(!format!("{:?}", page("b")).contains("SECRETTOKEN"));
        assert!(!format!("{:?}", media(None)).contains("\"t\""));
    }

    #[test]
    fn another_version_loads_empty_and_the_file_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_in(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"v":2,"pages":{"/a":{"base":"b","slug":"s","token":"t","url":"u","expires_at":null}}}"#).unwrap();
        assert_eq!(load(&path), Records::default());
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load(&path), Records::default());
        let mut r = Records::default();
        r.put_page(Path::new("/a"), page("b"));
        r.save(&path).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
        assert_eq!(load(&path), r);
        assert!(!path.with_extension("json.tmp").exists());
    }
}
