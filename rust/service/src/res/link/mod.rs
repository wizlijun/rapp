//! 分享外链 on the device that has the file (spec 2026-12-11-rapp-share-link): which files can be linked (`kind`), the
//! address names of pages (`slug`), what was uploaded before (`records`), the page of a Markdown file (`page`), the
//! Worker's HTTP (`worker`), and `make`, which puts it together.

pub mod fake;
pub mod kind;
pub mod page;
pub mod records;
pub mod slug;
pub mod worker;

use kind::{expires_at, kind_of, ttl_secs, Kind, MAX_MEDIA, MAX_PAGE};
use rapp_net::line::err;
use rapp_net::msg::Secret;
use records::{Media, Page, Records};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use worker::{WErr, Worker};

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

/// Where the Worker is and for how long links last. `Debug` shows the key as `Secret(…)`.
#[derive(Debug, Clone)]
pub struct Settings {
    pub base: String,
    pub key: Secret,
    /// 0 is forever; else 7, 30 or 90.
    pub days: u16,
}

impl Settings {
    /// `{"base","key","days"}`: a non-empty address and key, and days 0, 7, 30 or 90.
    pub fn from_json(v: &Value) -> Result<Settings, Fail> {
        let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or(Fail::BadSettings);
        let days = v["days"].as_u64().filter(|d| [0, 7, 30, 90].contains(d)).ok_or(Fail::BadSettings)?;
        Ok(Settings { base: text("base")?, key: Secret(text("key")?), days: days as u16 })
    }
}

/// A link that was made.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub url: String,
    /// ms since the epoch; `None` for forever.
    pub expires_at: Option<u64>,
    /// The page existed before (same address, new content), or the picture or video was sent before and is unchanged.
    pub updated: bool,
}

impl Made {
    pub fn reply(&self) -> Value {
        json!({"ok": true, "url": self.url, "expires_at": self.expires_at, "updated": self.updated})
    }
}

/// This device's folders: `data` holds the records (`local/`), `home` is what `res::local::fit` measures against.
#[derive(Debug, Clone)]
pub struct Place {
    pub data: PathBuf,
    pub home: PathBuf,
}

/// One link at a time per service: two at once would race on the records file.
static LINKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// An upload serves a new link when it lasts as long, give or take this much: links are counted in days, so one that
/// ends within a day of the new one lasts as long for the person who gets it (and the same picture shared again an hour
/// later is not sent again).
const SLACK_MS: u64 = 86_400_000;

/// How many times a new page tries another tail when its name is taken.
const NAME_TRIES: usize = 3;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, Fail> {
    tokio::task::spawn_blocking(f).await.map_err(|_| Fail::Res(err("failed")))
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What the Worker said, with the name of the file it was about when it was too big.
fn said(e: WErr, name: &str) -> Fail {
    match Fail::from(e) {
        Fail::TooBig(_) => Fail::TooBig(name.to_string()),
        f => f,
    }
}

/// Size and modification time; a file that is not there (any more) is `gone`.
fn stat(p: &Path) -> Result<(u64, u64), Fail> {
    let m = std::fs::metadata(p).ok().filter(|m| m.is_file()).ok_or_else(|| Fail::Res(err("gone")))?;
    Ok((m.len(), rapp_conn::res::store::mtime_ms(&m)))
}

/// The text of a page source, once it is known not to be over the page limit.
fn page_text(p: &Path) -> Result<String, Fail> {
    let (size, _) = stat(p)?;
    if size > MAX_PAGE {
        return Err(Fail::TooBig(name_of(p)));
    }
    let bytes = std::fs::read(p).map_err(|_| Fail::Res(err("gone")))?;
    Ok(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

/// `file` (which has passed its gate and is canonical) as a link on the Worker of `s`. Markdown becomes a page with
/// its own pictures and videos sent along; HTML goes up as it is; a picture or video goes up by itself. The records in
/// `<data>/local/share-links.json` are written only when it all worked.
pub async fn make(at: &Place, file: &Path, s: &Settings, now_ms: u64, today: &str) -> Result<Made, Fail> {
    let kind = kind_of(file).ok_or(Fail::Kind)?;
    let _one = LINKING.lock().await;
    let worker = Worker::new(&s.base, s.key.clone(), at.data.join("local").join("share-link-tmp"))?;
    let base = worker.base().to_string();
    let path = records::file_in(&at.data);
    let mut recs = {
        let path = path.clone();
        blocking(move || records::load(&path)).await?
    };
    let (ttl, until) = (ttl_secs(s.days), expires_at(s.days, now_ms));
    let enough = until.map(|u| u.saturating_sub(SLACK_MS));
    let name = name_of(file);
    let made = match kind {
        Kind::Media { mime, .. } => {
            let f = file.to_path_buf();
            let (size, mtime) = blocking(move || stat(&f)).await??;
            if size > MAX_MEDIA {
                return Err(Fail::TooBig(name));
            }
            if let Some(m) = recs.media(file, &base, size, mtime, enough) {
                return Ok(Made { url: m.url.clone(), expires_at: m.expires_at, updated: true });
            }
            let url = send(&worker, &mut recs, file, mime, size, mtime, ttl, until).await?;
            Made { url, expires_at: until, updated: false }
        }
        Kind::Html => {
            let f = file.to_path_buf();
            let html = blocking(move || page_text(&f)).await??;
            publish(&worker, &mut recs, file, &html, ttl, until, today).await?
        }
        Kind::Markdown => {
            let (f, home, data) = (file.to_path_buf(), at.home.clone(), at.data.clone());
            let (md, found) = blocking(move || {
                let md = page_text(&f)?;
                let found = page::locals(&f, &md, &home, &data)?;
                Ok::<_, Fail>((md, found))
            })
            .await??;
            let mut urls: HashMap<String, (String, bool)> = HashMap::new();
            let mut done: HashMap<PathBuf, String> = HashMap::new();
            for (written, local) in found {
                let Kind::Media { mime, .. } = local.kind else { continue };
                let url = match done.get(&local.path) {
                    Some(u) => u.clone(),
                    None => {
                        let url = match recs.media(&local.path, &base, local.size, local.mtime, enough) {
                            Some(m) => m.url.clone(),
                            None => {
                                send(&worker, &mut recs, &local.path, mime, local.size, local.mtime, ttl, until).await?
                            }
                        };
                        done.insert(local.path.clone(), url.clone());
                        url
                    }
                };
                urls.insert(written, (url, mime.starts_with("video/")));
            }
            let title = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let html = page::render(&title, &md, &urls);
            if html.len() as u64 > MAX_PAGE {
                return Err(Fail::TooBig(name));
            }
            publish(&worker, &mut recs, file, &html, ttl, until, today).await?
        }
    };
    // The link works whether or not it is remembered; a record that could not be written only means the next share
    // makes a new page.
    let _ = blocking(move || recs.save(&path)).await;
    Ok(made)
}

/// Sends a picture or video with a fresh edit token and notes it in `recs`. Its address.
#[allow(clippy::too_many_arguments)]
async fn send(
    worker: &Worker,
    recs: &mut Records,
    file: &Path,
    mime: &str,
    size: u64,
    mtime: u64,
    ttl: u64,
    until: Option<u64>,
) -> Result<String, Fail> {
    let name = name_of(file);
    let token = slug::edit_token(&mut rand::rng());
    let up = worker.upload(file, mime, &token, ttl, &name).await.map_err(|e| said(e, &name))?;
    let url = up.url.clone();
    let base = worker.base().to_string();
    let media = Media { base, id: up.id, ext: up.ext, token, url: up.url, expires_at: until, size, mtime };
    recs.put_media(file, media);
    Ok(url)
}

/// Puts `html` up as the page of `file`: over its old page when there is one and the Worker still takes its token,
/// else as a new page under a fresh name (another tail when the name is taken, a few times).
async fn publish(
    worker: &Worker,
    recs: &mut Records,
    file: &Path,
    html: &str,
    ttl: u64,
    until: Option<u64>,
    today: &str,
) -> Result<Made, Fail> {
    let name = name_of(file);
    let base = worker.base().to_string();
    if let Some(old) = recs.page(file, &base).cloned() {
        match worker.publish(&old.slug, &old.token, html, ttl, &name).await {
            Ok(url) => {
                recs.put_page(file, Page { url: url.clone(), expires_at: until, ..old });
                return Ok(Made { url, expires_at: until, updated: true });
            }
            Err(WErr::Conflict) => recs.forget_page(file),
            Err(e) => return Err(said(e, &name)),
        }
    }
    let token = slug::edit_token(&mut rand::rng());
    for _ in 0..NAME_TRIES {
        let tail = slug::tail(&mut rand::rng());
        let slug = slug::slug(&name, today, &tail);
        match worker.publish(&slug, &token, html, ttl, &name).await {
            Ok(url) => {
                recs.put_page(file, Page { base, slug, token, url: url.clone(), expires_at: until });
                return Ok(Made { url, expires_at: until, updated: false });
            }
            Err(WErr::Conflict) => continue,
            Err(e) => return Err(said(e, &name)),
        }
    }
    Err(Fail::WorkerFailed)
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::fake::FakeWorker;
    use std::fs;
    use std::time::Duration;

    const KEY: &str = "K3y-for-tests";
    const NOW: u64 = 1_765_400_000_000;
    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 0];

    /// A home, a data folder and a document folder `d` of one test, removed with it.
    struct Rig {
        _t: tempfile::TempDir,
        at: Place,
        d: PathBuf,
    }

    fn rig() -> Rig {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let at = Place { data: root.join("data"), home: root.join("home") };
        let d = root.join("d");
        for p in [&at.data, &at.home, &d] {
            fs::create_dir_all(p).unwrap();
        }
        Rig { _t: t, at, d }
    }

    impl Rig {
        fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let p = self.d.join(name);
            fs::write(&p, bytes).unwrap();
            p
        }

        /// The records file as it is now (None: there is none).
        fn records(&self) -> Option<Vec<u8>> {
            fs::read(records::file_in(&self.at.data)).ok()
        }
    }

    fn settings(w: &FakeWorker, days: u16) -> Settings {
        Settings { base: w.base.clone(), key: Secret(KEY.into()), days }
    }

    fn paths(w: &FakeWorker) -> Vec<String> {
        w.seen().into_iter().map(|s| s.path).collect()
    }

    fn published(w: &FakeWorker, i: usize) -> Value {
        serde_json::from_slice(&w.seen()[i].body).unwrap()
    }

    /// A different modification time, a second later than it was.
    fn touch(p: &Path) {
        let f = fs::OpenOptions::new().write(true).open(p).unwrap();
        let was = f.metadata().unwrap().modified().unwrap();
        f.set_modified(was + Duration::from_secs(1)).unwrap();
    }

    /// The distinct uploaded addresses a page shows, in order.
    fn f_urls(w: &FakeWorker, html: &str) -> Vec<String> {
        let marker = format!("{}/f/", w.base);
        let mut out: Vec<String> = Vec::new();
        for part in html.split(marker.as_str()).skip(1) {
            let id: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
            let url = format!("{marker}{id}");
            if !out.contains(&url) {
                out.push(url);
            }
        }
        out
    }

    #[test]
    fn settings_come_from_json() {
        let s = Settings::from_json(&json!({"base": "https://s.example", "key": "k", "days": 7})).unwrap();
        assert_eq!((s.base.as_str(), s.key.0.as_str(), s.days), ("https://s.example", "k", 7));
        for days in [0, 30, 90] {
            let s = Settings::from_json(&json!({"base": "https://s", "key": "k", "days": days})).unwrap();
            assert_eq!(s.days, days);
        }
        for bad in [
            json!({"base": "https://s", "key": "k", "days": 5}),
            json!({"base": "https://s", "key": "k", "days": -1}),
            json!({"base": "https://s", "key": "k", "days": "30"}),
            json!({"base": "https://s", "key": "k"}),
            json!({"base": "https://s", "key": "", "days": 30}),
            json!({"base": "https://s", "days": 30}),
            json!({"key": "k", "days": 30}),
            json!({"base": "", "key": "k", "days": 30}),
        ] {
            assert!(matches!(Settings::from_json(&bad), Err(Fail::BadSettings)), "{bad}");
        }
        assert!(!format!("{s:?}").contains("\"k\""));
        let m = Made { url: "https://s/x".into(), expires_at: None, updated: true };
        assert_eq!(m.reply(), json!({"ok": true, "url": "https://s/x", "expires_at": null, "updated": true}));
        let m = Made { url: "https://s/y".into(), expires_at: Some(5), updated: false };
        assert_eq!(m.reply(), json!({"ok": true, "url": "https://s/y", "expires_at": 5, "updated": false}));
    }

    #[tokio::test]
    async fn a_document_goes_up_with_its_pictures_and_again_at_the_same_address() {
        let r = rig();
        let w = FakeWorker::start(KEY).await;
        let s30 = settings(&w, 30);
        r.put("a.png", PNG);
        let b = r.put("b.png", PNG);
        let md = r.put("周报.md", "# 周报\n\n![a](a.png)\n\n<img src=\"b.png\">\n".as_bytes());
        let m1 = make(&r.at, &md, &s30, NOW, "2026-12-11").await.unwrap();
        assert_eq!((m1.updated, m1.expires_at), (false, Some(NOW + 30 * 86_400_000)));
        assert_eq!(paths(&w), ["/upload", "/upload", "/publish"]);
        let seen = w.seen();
        assert_eq!((seen[0].content_type.as_str(), seen[0].expires_in), ("image/png", Some(2_592_000)));
        let p1 = published(&w, 2);
        let html = p1["html"].as_str().unwrap();
        let ups = f_urls(&w, html);
        assert_eq!(ups.len(), 2, "{html}");
        assert!(!html.contains("a.png\"") && !html.contains("\"b.png\""), "{html}");
        assert!(html.contains("<title>周报</title>"));
        assert_eq!(p1["expires_in_seconds"].as_u64(), Some(2_592_000));
        assert_eq!(p1["metadata"]["original_filename"].as_str(), Some("周报.md"));
        let slug1 = p1["slug"].as_str().unwrap().to_string();
        assert!(slug1.starts_with("2026-12-11-untitled-") && slug::valid(&slug1), "{slug1}");
        assert_eq!(m1.url, format!("{}/{slug1}", w.base));
        assert!(r.records().is_some());

        // b.png and the text change; shared again the next day.
        fs::write(&b, [PNG, b"more"].concat()).unwrap();
        touch(&b);
        fs::write(&md, "# 周报\n\n第二版\n\n![a](a.png)\n\n<img src=\"b.png\">\n").unwrap();
        let m2 = make(&r.at, &md, &s30, NOW + 1, "2026-12-12").await.unwrap();
        assert_eq!((m2.url == m1.url, m2.updated), (true, true));
        assert_eq!(m2.expires_at, Some(NOW + 1 + 30 * 86_400_000));
        assert_eq!(paths(&w)[3..], ["/upload", "/publish"]);
        assert_eq!(w.seen()[3].body, [PNG, b"more"].concat(), "only b.png goes up again");
        let p2 = published(&w, 4);
        assert_eq!((p2["slug"].as_str(), p2["edit_token"].as_str()), (Some(slug1.as_str()), p1["edit_token"].as_str()));
        let html2 = p2["html"].as_str().unwrap();
        let ups2 = f_urls(&w, html2);
        assert!(html2.contains("第二版") && ups2.len() == 2, "{html2}");
        assert_eq!((ups2[0] == ups[0], ups2[1] == ups[1]), (true, false), "a.png kept, b.png new");

        // For 90 days: what lasts only 30 goes up again; the page is the same.
        let m4 = make(&r.at, &md, &settings(&w, 90), NOW + 2, "2026-12-12").await.unwrap();
        assert_eq!(paths(&w)[5..], ["/upload", "/upload", "/publish"]);
        assert_eq!(w.seen()[5].expires_in, Some(90 * 86_400));
        assert_eq!((m4.url, m4.updated, m4.expires_at), (m1.url, true, Some(NOW + 2 + 90 * 86_400_000)));

        // Another Worker: a page of its own, the pictures go up there too.
        let w2 = FakeWorker::start(KEY).await;
        let m3 = make(&r.at, &md, &settings(&w2, 30), NOW + 3, "2026-12-12").await.unwrap();
        assert_eq!(paths(&w2), ["/upload", "/upload", "/publish"]);
        assert!(!m3.updated && m3.url.starts_with(&w2.base));
        assert_ne!(published(&w2, 2)["slug"], json!(slug1));
    }

    #[tokio::test]
    async fn pictures_and_videos_go_up_directly_and_are_kept_while_unchanged() {
        let r = rig();
        let w = FakeWorker::start(KEY).await;
        let s = settings(&w, 30);
        let mov = r.put("x.MOV", b"moov....");
        let m1 = make(&r.at, &mov, &s, NOW, "2026-12-11").await.unwrap();
        let seen = w.seen();
        assert_eq!(paths(&w), ["/upload"]);
        assert_eq!((seen[0].content_type.as_str(), seen[0].filename.as_deref()), ("video/quicktime", Some("x.MOV")));
        assert_eq!(seen[0].body, b"moov....");
        assert_eq!(seen[0].edit_token.len(), 32);
        assert!(m1.url.starts_with(&format!("{}/f/", w.base)) && m1.url.ends_with(".mov"), "{}", m1.url);
        assert_eq!((m1.updated, m1.expires_at), (false, Some(NOW + 30 * 86_400_000)));
        let m2 = make(&r.at, &mov, &s, NOW + 5, "2026-12-11").await.unwrap();
        assert_eq!(paths(&w).len(), 1, "nothing is sent again");
        assert_eq!((m2.url.as_str(), m2.updated, m2.expires_at), (m1.url.as_str(), true, m1.expires_at));
        touch(&mov);
        let m3 = make(&r.at, &mov, &s, NOW + 6, "2026-12-11").await.unwrap();
        assert_eq!(paths(&w), ["/upload", "/upload"]);
        assert!(m3.url != m1.url && !m3.updated);
        // Two days on it would end two days early: it goes up again.
        let m4 = make(&r.at, &mov, &s, NOW + 6 + 2 * 86_400_000, "2026-12-13").await.unwrap();
        assert_eq!(paths(&w).len(), 3);
        assert!(m4.url != m3.url && !m4.updated);
    }

    #[tokio::test]
    async fn html_goes_up_as_it_is() {
        let r = rig();
        let w = FakeWorker::start(KEY).await;
        let text = "<!doctype html><title>x</title><img src=\"a.png\"> 中文 &amp;\r\n";
        r.put("a.png", PNG);
        let f = r.put("Page One.HTM", text.as_bytes());
        let m = make(&r.at, &f, &settings(&w, 7), NOW, "2026-12-11").await.unwrap();
        assert_eq!(paths(&w), ["/publish"]);
        let p = published(&w, 0);
        assert_eq!(p["html"].as_str(), Some(text));
        let slug = p["slug"].as_str().unwrap();
        assert!(slug.starts_with("2026-12-11-page-one-") && m.url.ends_with(slug), "{slug}");
        assert_eq!(p["expires_in_seconds"].as_u64(), Some(7 * 86_400));
        assert_eq!((m.updated, m.expires_at), (false, Some(NOW + 7 * 86_400_000)));
    }

    #[tokio::test]
    async fn forever_is_a_hundred_years() {
        let r = rig();
        let w = FakeWorker::start(KEY).await;
        r.put("a.png", PNG);
        let md = r.put("a.md", b"![](a.png)");
        let m = make(&r.at, &md, &settings(&w, 0), NOW, "2026-12-11").await.unwrap();
        assert_eq!(w.seen()[0].expires_in, Some(3_153_600_000));
        assert_eq!(published(&w, 1)["expires_in_seconds"].as_u64(), Some(3_153_600_000));
        assert_eq!(m.expires_at, None);
        // A forever picture serves any later share; a 30-day one does not serve forever.
        make(&r.at, &md, &settings(&w, 30), NOW + 1, "2026-12-11").await.unwrap();
        assert_eq!(paths(&w)[2..], ["/publish"]);
        let png = r.put("b.png", PNG);
        make(&r.at, &png, &settings(&w, 30), NOW + 2, "2026-12-11").await.unwrap();
        make(&r.at, &png, &settings(&w, 0), NOW + 3, "2026-12-11").await.unwrap();
        assert_eq!(paths(&w)[3..], ["/upload", "/upload"]);
    }

    #[tokio::test]
    async fn what_cannot_be_linked_says_why_and_keeps_no_record() {
        let r = rig();
        let w = FakeWorker::start(KEY).await;
        let s = settings(&w, 30);
        let pdf = r.put("a.pdf", b"%PDF");
        assert!(matches!(make(&r.at, &pdf, &s, NOW, "2026-12-11").await, Err(Fail::Kind)));
        let big = r.put("a.html", b"");
        fs::File::options().write(true).open(&big).unwrap().set_len(26 << 20).unwrap();
        match make(&r.at, &big, &s, NOW, "2026-12-11").await {
            Err(Fail::TooBig(name)) => assert_eq!(name, "a.html"),
            other => panic!("{other:?}"),
        }
        let video = r.put("v.mp4", b"");
        fs::File::options().write(true).open(&video).unwrap().set_len((50 << 20) + 1).unwrap();
        match make(&r.at, &video, &s, NOW, "2026-12-11").await {
            Err(Fail::TooBig(name)) => assert_eq!(name, "v.mp4"),
            other => panic!("{other:?}"),
        }
        assert!(w.seen().is_empty());
        let ok = r.put("b.html", b"<p>b</p>");
        let other = Settings { key: Secret("another".into()), ..settings(&w, 30) };
        assert!(matches!(make(&r.at, &ok, &other, NOW, "2026-12-11").await, Err(Fail::BadKey)));
        assert_eq!(r.records(), None);
        // One that worked, then failures leave the records as they were.
        make(&r.at, &ok, &s, NOW, "2026-12-11").await.unwrap();
        let before = r.records().unwrap();
        r.put("p.png", PNG);
        let md = r.put("c.md", b"![](p.png)");
        w.next(200, "<html>");
        assert!(matches!(make(&r.at, &md, &s, NOW, "2026-12-11").await, Err(Fail::WorkerFailed)));
        w.next(413, "too big");
        match make(&r.at, &md, &s, NOW, "2026-12-11").await {
            Err(Fail::TooBig(name)) => assert_eq!(name, "p.png"),
            other => panic!("{other:?}"),
        }
        let n = w.seen().len();
        w.next(503, "down");
        assert!(matches!(make(&r.at, &ok, &s, NOW + 1, "2026-12-11").await, Err(Fail::WorkerFailed)));
        assert_eq!(w.seen().len(), n + 1);
        assert_eq!(r.records().unwrap(), before);
    }

    #[tokio::test]
    async fn a_taken_name_gets_a_new_tail_and_a_lost_token_a_new_page() {
        let r = rig();
        let w = FakeWorker::start(KEY).await;
        let s = settings(&w, 30);
        let f = r.put("note.html", b"<p>1</p>");
        w.next(409, r#"{"error":"slug_conflict"}"#);
        let m = make(&r.at, &f, &s, NOW, "2026-12-11").await.unwrap();
        assert_eq!(paths(&w), ["/publish", "/publish"]);
        let (a, b) = (published(&w, 0), published(&w, 1));
        assert_ne!(a["slug"], b["slug"]);
        assert!(slug::valid(b["slug"].as_str().unwrap()) && m.url.ends_with(b["slug"].as_str().unwrap()));

        let g = r.put("other.html", b"<p>2</p>");
        for _ in 0..3 {
            w.next(409, r#"{"error":"slug_conflict"}"#);
        }
        assert!(matches!(make(&r.at, &g, &s, NOW, "2026-12-11").await, Err(Fail::WorkerFailed)));
        assert_eq!(paths(&w).len(), 5, "three tries, no more");

        // The Worker no longer takes the page's token: a new page, and it is the one kept.
        w.next(409, r#"{"error":"slug_conflict"}"#);
        let m2 = make(&r.at, &f, &s, NOW + 1, "2026-12-11").await.unwrap();
        let (old, new) = (published(&w, 5), published(&w, 6));
        assert_eq!((old["slug"].clone(), old["edit_token"].clone()), (b["slug"].clone(), b["edit_token"].clone()));
        assert!(new["slug"] != b["slug"] && new["edit_token"] != b["edit_token"]);
        assert!(m2.url != m.url && !m2.updated);
        make(&r.at, &f, &s, NOW + 2, "2026-12-11").await.unwrap();
        assert_eq!(published(&w, 7)["slug"], new["slug"]);
    }

    #[test]
    fn fails_speak_in_words() {
        assert_eq!(Fail::Kind.reply(), json!({"ok": false, "error": "unsupported kind"}));
        assert_eq!(Fail::TooBig("a.mp4".into()).reply(), json!({"ok": false, "error": "too big", "name": "a.mp4"}));
        let res = Fail::Res(err("gone"));
        assert_eq!((res.word(), res.reply()), ("gone", err("gone")));
    }
}
