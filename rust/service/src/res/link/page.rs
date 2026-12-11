//! The Markdown page of a link: which local pictures and videos it points at, and the page itself with those replaced
//! by their links (spec 2026-12-11-rapp-share-link).

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag, TagEnd};

use super::kind::{kind_of, Kind, MAX_MEDIA};
use super::Fail;
use crate::res::local::fit;

/// A picture or video the page points at, on this device.
#[derive(Debug, Clone)]
pub struct Local {
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub mtime: u64,
}

const STYLE: &str = "\
:root { color-scheme: light dark; }
body { margin: 0; background: #fff; color: #1f2328;
  font: 16px/1.7 -apple-system, BlinkMacSystemFont, 'Segoe UI', 'PingFang SC', 'Microsoft YaHei', 'Noto Sans CJK SC', sans-serif; }
article { max-width: 46em; margin: 0 auto; padding: 2em 1.2em 4em; overflow-wrap: break-word; }
h1, h2, h3, h4 { line-height: 1.3; margin: 1.6em 0 0.6em; }
h1 { font-size: 1.9em; }
h2 { font-size: 1.5em; }
a { color: #0969da; }
img, video { max-width: 100%; height: auto; }
code { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.9em;
  background: #eff1f3; padding: 0.15em 0.35em; border-radius: 4px; }
pre { background: #f4f5f7; padding: 1em; border-radius: 8px; overflow-x: auto; line-height: 1.5; }
pre code { background: none; padding: 0; }
table { border-collapse: collapse; display: block; overflow-x: auto; }
th, td { border: 1px solid #d0d7de; padding: 0.4em 0.8em; }
blockquote { margin: 1em 0; padding: 0 1em; color: #59636e; border-left: 4px solid #d0d7de; }
hr { border: 0; border-top: 1px solid #d0d7de; }
@media (prefers-color-scheme: dark) {
  body { background: #0d1117; color: #e6edf3; }
  a { color: #4493f8; }
  code { background: #262c36; }
  pre { background: #161b22; }
  th, td { border-color: #3d444d; }
  blockquote { color: #9198a1; border-color: #3d444d; }
  hr { border-top-color: #3d444d; }
}
";

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Where the values of `src=` attributes are in some HTML: quoted with either quote, or bare.
fn src_values(html: &str) -> Vec<Range<usize>> {
    let b = html.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 <= b.len() {
        let after_space = i > 0 && b[i - 1].is_ascii_whitespace();
        if after_space && b[i..i + 3].eq_ignore_ascii_case(b"src") {
            let mut j = i + 3;
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < b.len() && b[j] == b'=' {
                j += 1;
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < b.len() {
                    let (start, end) = if b[j] == b'"' || b[j] == b'\'' {
                        let q = b[j];
                        let s = j + 1;
                        (s, b[s..].iter().position(|c| *c == q).map_or(b.len(), |p| s + p))
                    } else {
                        (j, b[j..].iter().position(|c| c.is_ascii_whitespace() || *c == b'>').map_or(b.len(), |p| j + p))
                    };
                    out.push(start..end);
                    i = end.max(i + 3);
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// `html` with every `src` value that `f` knows replaced.
pub fn rewrite_src(html: &str, f: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    for r in src_values(html) {
        if let Some(new) = f(&html[r.clone()]) {
            out.push_str(&html[at..r.start]);
            out.push_str(&new);
            at = r.end;
        }
    }
    out.push_str(&html[at..]);
    out
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_FOOTNOTES
}

/// Every picture or video address the page names, as written, in order of first appearance.
fn references(md: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        if !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
    };
    for ev in Parser::new_ext(md, options()) {
        match ev {
            Event::Start(Tag::Image { dest_url, .. }) => add(&dest_url),
            Event::Html(h) | Event::InlineHtml(h) => src_values(&h).into_iter().for_each(|r| add(&h[r])),
            _ => {}
        }
    }
    out
}

/// The file a reference means, when it is one to take along: a relative or absolute path (not a URL), inside the document's
/// own folder, that may be listed and is a picture or video.
fn resolve(reference: &str, folder: &Path, home: &Path, data: &Path) -> Option<(PathBuf, Kind, u64, u64)> {
    if reference.starts_with('#') || reference.starts_with("//") {
        return None;
    }
    if let (Some(colon), slash) = (reference.find(':'), reference.find('/')) {
        if slash.is_none_or(|s| colon < s) {
            return None;
        }
    }
    let bare = reference.split(['?', '#']).next().unwrap_or("");
    if bare.is_empty() {
        return None;
    }
    let text = rapp_net::res_addr::decode(bare).unwrap_or_else(|| bare.to_string());
    let p = Path::new(&text);
    let joined = if p.is_absolute() { p.to_path_buf() } else { folder.join(p) };
    let canon = std::fs::canonicalize(&joined).ok()?;
    if !canon.starts_with(folder) {
        return None;
    }
    let (path, size) = fit(&canon, home, data).ok()?;
    let kind = kind_of(&path).filter(|k| matches!(k, Kind::Media { .. }))?;
    let mtime = std::fs::metadata(&path).ok().map(|m| rapp_conn::res::store::mtime_ms(&m))?;
    Some((path, kind, size, mtime))
}

/// The pictures and videos of the page that are on this device (inside the document's folder, one entry per spelling).
pub fn locals(doc: &Path, md: &str, home: &Path, data: &Path) -> Result<Vec<(String, Local)>, Fail> {
    let Some(folder) = doc.parent().and_then(|d| std::fs::canonicalize(d).ok()) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for r in references(md) {
        let Some((path, kind, size, mtime)) = resolve(&r, &folder, home, data) else { continue };
        if size > MAX_MEDIA {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            return Err(Fail::TooBig(name));
        }
        out.push((r, Local { path, kind, size, mtime }));
    }
    Ok(out)
}

/// The whole page. `urls` maps a reference as written to its link and whether it is a video.
pub fn render(title: &str, md: &str, urls: &HashMap<String, (String, bool)>) -> String {
    let mut events: Vec<Event> = Vec::new();
    let mut in_video = false;
    for ev in Parser::new_ext(md, options()) {
        if in_video {
            in_video = !matches!(ev, Event::End(TagEnd::Image));
            continue;
        }
        match ev {
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => match urls.get(dest_url.as_ref()) {
                Some((url, true)) => {
                    let tag = format!("<video controls preload=\"metadata\" src=\"{}\"></video>", escape(url));
                    events.push(Event::Html(CowStr::from(tag)));
                    in_video = true;
                }
                Some((url, false)) => {
                    events.push(Event::Start(Tag::Image { link_type, dest_url: CowStr::from(url.clone()), title, id }))
                }
                None => events.push(Event::Start(Tag::Image { link_type, dest_url, title, id })),
            },
            Event::Html(h) => events.push(Event::Html(CowStr::from(swap(&h, urls)))),
            Event::InlineHtml(h) => events.push(Event::InlineHtml(CowStr::from(swap(&h, urls)))),
            other => events.push(other),
        }
    }
    let mut body = String::new();
    html::push_html(&mut body, events.into_iter());
    format!(
        "<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{}</title><style>{STYLE}</style></head><body><article>{body}</article></body></html>",
        escape(title)
    )
}

fn swap(h: &str, urls: &HashMap<String, (String, bool)>) -> String {
    rewrite_src(h, &|v| urls.get(v).map(|u| escape(&u.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 0];

    #[cfg(unix)]
    fn written(got: &[(String, Local)]) -> Vec<&str> {
        got.iter().map(|g| g.0.as_str()).collect()
    }

    #[cfg(unix)]
    #[test]
    fn pictures_in_the_folder_are_found_and_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (d, home, data) = (root.join("d"), root.join("home"), root.join("data"));
        for dir in [d.join("图"), d.join("sub"), home.join(".ssh"), data.join("local")] {
            fs::create_dir_all(dir).unwrap();
        }
        let doc = d.join("doc.md");
        fs::write(&doc, "x").unwrap();
        fs::write(d.join("图/截图 1.png"), PNG).unwrap();
        fs::write(d.join("v.mp4"), PNG).unwrap();
        fs::write(d.join("sub/x.webp"), PNG).unwrap();
        fs::write(root.join("o.png"), PNG).unwrap();
        fs::write(home.join(".ssh/k.png"), PNG).unwrap();
        std::os::unix::fs::symlink(root.join("o.png"), d.join("link.png")).unwrap();
        let md = "![a](图/截图%201.png) ![b](<图/截图 1.png>) ![v](v.mp4)\n<img src=\"sub/x.webp\">\n\
                  ![o](../o.png) ![s](HOME/.ssh/k.png) ![l](link.png) ![w](https://x/y.png) ![d](data:image/png;base64,AA) [p](a.pdf)";
        let got = locals(&doc, &md.replace("HOME", home.to_str().unwrap()), &home, &data).unwrap();
        assert_eq!(written(&got), ["图/截图%201.png", "图/截图 1.png", "v.mp4", "sub/x.webp"]);
        assert_eq!(got[0].1.path, got[1].1.path);
        assert_eq!(got[2].1.size, PNG.len() as u64);
        assert!(matches!(got[2].1.kind, Kind::Media { ext: "mp4", .. }));
    }

    #[test]
    fn a_picture_in_the_data_folder_is_not_taken() {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (home, data) = (root.join("home"), root.join("data"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(data.join("local")).unwrap();
        fs::write(data.join("local/k.png"), PNG).unwrap();
        let doc = data.join("local/doc.md");
        fs::write(&doc, "x").unwrap();
        assert!(locals(&doc, "![](k.png)", &home, &data).unwrap().is_empty());
    }

    #[test]
    fn a_picture_over_50_mb_names_itself() {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (home, data) = (root.join("home"), root.join("data"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&data).unwrap();
        let doc = root.join("doc.md");
        fs::write(&doc, "x").unwrap();
        fs::File::create(root.join("big.png")).unwrap().set_len(MAX_MEDIA + 1).unwrap();
        match locals(&doc, "![](big.png)", &home, &data) {
            Err(Fail::TooBig(name)) => assert_eq!(name, "big.png"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_page_shows_its_pictures_and_videos_from_their_urls() {
        let urls = HashMap::from([
            ("a.png".to_string(), ("https://s/f/aaaaaaaaaaaa.png".to_string(), false)),
            ("v.mp4".to_string(), ("https://s/f/bbbbbbbbbbbb.mp4".to_string(), true)),
        ]);
        let html = render("周报", "# 标题\n\n![a](a.png)\n\n![v](v.mp4)\n\n<img src='a.png'>\n\n| x |\n|---|\n| 1 |\n", &urls);
        assert!(html.starts_with("<!doctype html>") && html.contains("<title>周报</title>"));
        assert!(html.contains(r#"src="https://s/f/aaaaaaaaaaaa.png""#) && html.contains("src='https://s/f/aaaaaaaaaaaa.png'"));
        assert!(html.contains(r#"<video controls preload="metadata" src="https://s/f/bbbbbbbbbbbb.mp4"></video>"#));
        assert!(html.contains("<table>") && html.contains("prefers-color-scheme: dark"));
        assert!(!html.contains(r#"="a.png""#) && !html.contains("='a.png'"));
        assert!(render("<x>&", "", &HashMap::new()).contains("<title>&lt;x&gt;&amp;</title>"));
    }
}
