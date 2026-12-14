//! The Markdown page of a link: which local pictures and videos it points at, and the page itself with those replaced
//! by their links (spec 2026-12-11-rapp-share-link). A YAML front matter folds into a 「文档信息」 bar at the top; a
//! `mermaid` code block is drawn by Pele (the renderer note.md uses, MIT, `pele.global.js` from npm pele 1.13.0),
//! inlined only into pages that have one. Until it has drawn, and whenever it cannot, the block stays readable code.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use pulldown_cmark::{html, CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};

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

/// Only on pages with a front matter: the folded 「文档信息」 bar.
const META_STYLE: &str = "\
details.meta { margin: 0 0 1.5em; border: 1px solid #d0d7de; border-radius: 8px; font-size: 0.9em; }
details.meta > summary { cursor: pointer; padding: 0.45em 0.9em; color: #59636e; }
details.meta[open] > summary { border-bottom: 1px solid #d0d7de; }
details.meta table { display: table; width: 100%; margin: 0; }
details.meta th, details.meta td { border: 0; border-top: 1px solid #eaeef2; padding: 0.35em 0.9em; vertical-align: top; text-align: left; }
details.meta tr:first-child th, details.meta tr:first-child td { border-top: 0; }
details.meta th { white-space: nowrap; color: #59636e; font-weight: 600; }
details.meta pre { margin: 0; padding: 0; background: none; font-size: 0.95em; white-space: pre-wrap; }
@media (prefers-color-scheme: dark) {
  details.meta, details.meta[open] > summary { border-color: #3d444d; }
  details.meta > summary, details.meta th { color: #9198a1; }
  details.meta th, details.meta td { border-top-color: #262c36; }
}
";

/// Only on pages with a diagram: its colours, light and dark (Pele paints with these variables).
const DIAGRAM_STYLE: &str = "\
figure.diagram { margin: 1.2em 0; }
.diagram-svg { overflow-x: auto; text-align: center;
  --pele-bg: #ffffff; --pele-fg: #1f2328; --pele-muted: #59636e; --pele-line: #57606a; --pele-surface: #f6f8fa;
  --pele-surface-alt: #eaeef2; --pele-border: #8c959f; --pele-accent: #0969da; }
.diagram-svg svg { max-width: 100%; height: auto; }
@media (prefers-color-scheme: dark) {
  .diagram-svg { --pele-bg: #0d1117; --pele-fg: #e6edf3; --pele-muted: #9198a1; --pele-line: #9198a1;
    --pele-surface: #161b22; --pele-surface-alt: #21262d; --pele-border: #6e7681; --pele-accent: #4493f8; }
}
";

/// Pele, from npm `pele` 1.13.0 (`dist/pele.global.js`, MIT, see `pele.LICENSE`); it defines `window.pele`.
const PELE: &str = include_str!("pele.global.js");

/// Draws every diagram it can; a block it cannot draw (or a page where Pele did not load) keeps showing its code.
const DRAW: &str = "(function(){var P=window.pele;if(!P||!P.render)return;\
var font=getComputedStyle(document.body).fontFamily;\
document.querySelectorAll('figure.diagram').forEach(function(box){var src=box.querySelector('pre.diagram-src');if(!src)return;\
try{var r=P.render(src.textContent,{links:false,images:false,fontFamily:font,maxWidth:box.clientWidth||undefined});\
var out=document.createElement('div');out.className='diagram-svg';out.innerHTML=r.svg;if(!out.querySelector('svg'))return;\
box.insertBefore(out,src);src.hidden=true;box.className+=' drawn';}catch(e){box.className+=' failed';}});})();";

/// A YAML front matter at the very start (`---` … `---` or `...`): its text and the Markdown after it. Only when
/// its first line of content reads `key: …`, so a page that opens with a rule is left alone.
fn split_front(md: &str) -> Option<(&str, &str)> {
    let rest = md.strip_prefix('\u{feff}').unwrap_or(md);
    let first = rest.find('\n')?;
    if rest[..first].trim_end() != "---" {
        return None;
    }
    let mut at = first + 1;
    while at <= rest.len() {
        let end = rest[at..].find('\n').map_or(rest.len(), |e| at + e);
        let line = rest[at..end].trim_end();
        if line == "---" || line == "..." {
            let front = &rest[first + 1..at];
            let opens = front.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'));
            return opens.filter(|l| key_of(l).is_some()).map(|_| (front, &rest[(end + 1).min(rest.len())..]));
        }
        at = end + 1;
    }
    None
}

/// The key of a top-level `key: value` line.
fn key_of(line: &str) -> Option<(&str, &str)> {
    if line.starts_with([' ', '\t', '-', '#']) {
        return None;
    }
    let colon = line.find(':')?;
    let rest = &line[colon + 1..];
    if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let key = line[..colon].trim().trim_matches(['"', '\'']);
    (!key.is_empty()).then_some((key, rest.trim()))
}

/// One value for the table: a plain one-liner loses its quotes, `[a, b]` becomes `a, b`; a value over several lines
/// keeps its lines.
fn shown(first: &str, more: &[&str]) -> String {
    if more.iter().all(|l| l.trim().is_empty()) && !matches!(first, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
        let v = first.trim();
        let quoted = v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')));
        let v = if quoted { &v[1..v.len() - 1] } else { v };
        let v = v.strip_prefix('[').and_then(|x| x.strip_suffix(']')).map_or(v, str::trim);
        return escape(v);
    }
    let lines: Vec<&str> = more.iter().copied().skip_while(|l| l.trim().is_empty()).collect();
    let lines = &lines[..lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |p| p + 1)];
    let indent = lines.iter().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    let mut text = String::new();
    if !first.is_empty() && !first.starts_with(['|', '>']) {
        text.push_str(first);
        text.push('\n');
    }
    for l in lines {
        text.push_str(l.get(indent..).unwrap_or(l.trim_start()));
        text.push('\n');
    }
    format!("<pre>{}</pre>", escape(text.trim_end()))
}

/// The folded 「文档信息」 bar: one row per top-level key, in order.
fn meta(front: &str) -> String {
    let mut rows: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    for line in front.lines() {
        match key_of(line) {
            Some((k, v)) => rows.push((k, v, Vec::new())),
            None if line.trim_start().starts_with('#') && line.starts_with('#') => {}
            None => {
                if let Some(r) = rows.last_mut() {
                    r.2.push(line);
                }
            }
        }
    }
    let mut out = String::from("<details class=\"meta\"><summary>文档信息</summary><table><tbody>");
    for (k, v, more) in &rows {
        out.push_str(&format!("<tr><th>{}</th><td>{}</td></tr>", escape(k), shown(v, more)));
    }
    out.push_str("</tbody></table></details>\n");
    out
}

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
    let body = split_front(md).map_or(md, |(_, b)| b);
    for ev in Parser::new_ext(body, options()) {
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
    let (front, md) = split_front(md).map_or((None, md), |(f, b)| (Some(f), b));
    let mut events: Vec<Event> = Vec::new();
    let mut in_video = false;
    let mut diagram: Option<String> = None;
    let mut diagrams = 0;
    for ev in Parser::new_ext(md, options()) {
        if in_video {
            in_video = !matches!(ev, Event::End(TagEnd::Image));
            continue;
        }
        if let Some(code) = diagram.as_mut() {
            match ev {
                Event::Text(t) => code.push_str(&t),
                Event::End(TagEnd::CodeBlock) => {
                    let tag = format!(
                        "<figure class=\"diagram\"><pre class=\"diagram-src\"><code class=\"language-mermaid\">{}</code></pre></figure>\n",
                        escape(code)
                    );
                    events.push(Event::Html(CowStr::from(tag)));
                    diagram = None;
                    diagrams += 1;
                }
                _ => {}
            }
            continue;
        }
        match ev {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref lang)))
                if lang.split_whitespace().next().is_some_and(|l| l.eq_ignore_ascii_case("mermaid")) =>
            {
                diagram = Some(String::new());
            }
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
    let mut body = front.map(meta).unwrap_or_default();
    html::push_html(&mut body, events.into_iter());
    let mut style = String::from(STYLE);
    if front.is_some() {
        style.push_str(META_STYLE);
    }
    let mut tail = String::new();
    if diagrams > 0 {
        style.push_str(DIAGRAM_STYLE);
        tail = format!("<script>{PELE}</script><script>{DRAW}</script>");
    }
    format!(
        "<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{}</title><style>{style}</style></head><body><article>{body}</article>{tail}</body></html>",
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
    fn a_front_matter_folds_into_a_table_at_the_top() {
        let md = "---\ntype: Review\ntitle: \"周报：一\"\ntags: [rapp, Host]\ngenerated: { by: x, at: 2026 }\n# a comment\nsources:\n  - id: main\n    resource: /p/a.md\n---\n\n# 标题\n\n正文\n";
        let html = render("周报", md, &HashMap::new());
        let body = &html[html.find("<article>").unwrap()..];
        assert!(body.starts_with("<article><details class=\"meta\"><summary>文档信息</summary><table><tbody>"), "{body}");
        assert!(!body.contains("<details class=\"meta\" open"));
        for row in [
            "<tr><th>type</th><td>Review</td></tr>",
            "<tr><th>title</th><td>周报：一</td></tr>",
            "<tr><th>tags</th><td>rapp, Host</td></tr>",
            "<tr><th>generated</th><td>{ by: x, at: 2026 }</td></tr>",
            "<tr><th>sources</th><td><pre>- id: main\n  resource: /p/a.md</pre></td></tr>",
        ] {
            assert!(body.contains(row), "{row} in {body}");
        }
        assert!(body.contains("</details>\n<h1>标题</h1>"));
        assert!(!body.contains("<hr />") && !body.contains("type: Review") && !body.contains("comment"));
        assert!(html.contains("details.meta") && html.contains("prefers-color-scheme: dark"));
    }

    #[test]
    fn only_a_real_front_matter_is_taken() {
        assert_eq!(split_front("---\na: 1\n---\nx"), Some(("a: 1\n", "x")));
        assert_eq!(split_front("\u{feff}---\r\na: 1\r\n...\r\nx"), Some(("a: 1\r\n", "x")));
        assert_eq!(split_front("---\n\n正文一段\n---\nx"), None);
        assert_eq!(split_front("---\na: 1\nno end"), None);
        assert_eq!(split_front("x\n---\na: 1\n---\n"), None);
        assert_eq!(split_front("---\nhttp://x\n---\n"), None);
    }

    #[test]
    fn a_mermaid_block_is_drawn_and_stays_code_until_then() {
        let md = "# 图\n\n```mermaid\nflowchart LR\n  a[\"甲<br/>乙\"] --> b\n```\n\n```Mermaid title\nmindmap\n  root\n```\n\n```rust\nlet a = 1;\n```\n";
        let html = render("图", md, &HashMap::new());
        let src = "<figure class=\"diagram\"><pre class=\"diagram-src\"><code class=\"language-mermaid\">flowchart LR\n  a[&quot;甲&lt;br/&gt;乙&quot;] --&gt; b\n</code></pre></figure>";
        assert!(html.contains(src), "{html}");
        assert!(html.contains("<code class=\"language-mermaid\">mindmap\n  root\n</code>"));
        assert!(html.contains("<pre><code class=\"language-rust\">let a = 1;\n</code></pre>"));
        assert_eq!(html.matches("<figure class=\"diagram\">").count(), 2);
        // The renderer and the drawing go along, once, after the article; the code is shown unless the drawing worked.
        assert_eq!(html.matches(PELE).count(), 1);
        assert!(html.contains(&format!("</article><script>{PELE}</script><script>{DRAW}</script></body>")));
        assert!(PELE.starts_with("/*! Pele 1.13.0 | MIT License") && PELE.contains("var pele="));
        assert!(!PELE.to_ascii_lowercase().contains("</script") && !PELE.contains("<!--"));
        assert!(DRAW.contains("if(!P||!P.render)return;") && DRAW.contains("catch(e){box.className+=' failed';}"));
        let drew = DRAW.find("src.hidden=true").unwrap();
        assert!(DRAW.find("P.render(").unwrap() < drew && DRAW.find("out.querySelector('svg'))return;").unwrap() < drew);
        assert!(!html.contains("hidden>") && !STYLE.contains("diagram") && !DIAGRAM_STYLE.contains("display: none"));
        assert!(html.contains("--pele-fg") && DIAGRAM_STYLE.contains("prefers-color-scheme: dark"));
    }

    #[test]
    fn a_page_without_front_matter_or_diagrams_is_as_before() {
        let md = "# 标题\n\n---\n\n段落 **粗**\n\n```js\nx()\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] 做完\n\n脚注[^1]\n\n[^1]: 注\n";
        let mut body = String::new();
        html::push_html(&mut body, Parser::new_ext(md, options()));
        let before = format!(
            "<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
             <title>t</title><style>{STYLE}</style></head><body><article>{body}</article></body></html>"
        );
        assert_eq!(render("t", md, &HashMap::new()), before);
        assert!(!before.contains("<script"));
    }

    /// Renders one file to a page for a look, nothing sent:
    /// `RAPP_PAGE_IN=doc.md RAPP_PAGE_OUT=doc.html cargo test -p rapp-service render_a_file -- --ignored`
    #[test]
    #[ignore]
    fn render_a_file() {
        let (Ok(i), Ok(o)) = (std::env::var("RAPP_PAGE_IN"), std::env::var("RAPP_PAGE_OUT")) else { return };
        let md = fs::read_to_string(&i).unwrap();
        let title = Path::new(&i).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        fs::write(o, render(&title, &md, &HashMap::new())).unwrap();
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
