//! Reading a canvas's files from the repo into a `Bundle` (D30), and the one check every file
//! read goes through: the path stays inside the root it is read from (D31).

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::bundle::{wanted_files, wanted_templates, Bundle, SourceFile};
use crate::doc::Canvas;

/// The most a source, template or text diagram may be.
pub const FILE_MAX: u64 = 256 * 1024;
/// The most template files read from a canvas directory's `templates/`.
pub const TEMPLATES_MAX: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadErr {
    /// The path leaves the root: absolute, `~`, a drive letter, `..`, or a link pointing out.
    Outside,
    NotFound,
    TooBig,
    /// Not UTF-8.
    NotText,
    Io(String),
}

impl LoadErr {
    /// The word the file channel answers with.
    pub fn word(&self) -> &'static str {
        match self {
            LoadErr::Outside => "outside",
            LoadErr::NotFound => "not_found",
            LoadErr::TooBig => "too_big",
            LoadErr::NotText => "not_text",
            LoadErr::Io(_) => "io",
        }
    }
}

/// Why a template file is in `Bundle::unreadable`.
fn reason(e: &LoadErr) -> String {
    match e {
        LoadErr::TooBig => format!("超过 {} KiB", FILE_MAX / 1024),
        LoadErr::NotText => "不是文字".into(),
        LoadErr::Outside => "不在画布目录里".into(),
        LoadErr::NotFound | LoadErr::Io(_) => "读不出来".into(),
    }
}

impl From<std::io::Error> for LoadErr {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            ErrorKind::NotFound => LoadErr::NotFound,
            _ => LoadErr::Io(e.to_string()),
        }
    }
}

/// Whether `rel` leaves wherever it is joined to, by its text alone. `\\` counts as a separator
/// too, so a path written on Windows is judged the same.
fn escapes(rel: &str) -> bool {
    let b = rel.as_bytes();
    let drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    rel.starts_with(['/', '\\', '~']) || drive || Path::new(rel).is_absolute() || rel.split(['/', '\\']).any(|s| s == "..")
}

/// `root/rel` as a real path, if it is under `root` once links are followed.
pub fn inside(root: &Path, rel: &str) -> Result<PathBuf, LoadErr> {
    if escapes(rel) {
        return Err(LoadErr::Outside);
    }
    let root = root.canonicalize()?;
    let path = root.join(rel).canonicalize()?;
    if !path.starts_with(&root) {
        return Err(LoadErr::Outside);
    }
    Ok(path)
}

pub fn read_bytes(root: &Path, rel: &str, max: u64) -> Result<Vec<u8>, LoadErr> {
    read_at(&inside(root, rel)?, max)
}

pub fn read_text(root: &Path, rel: &str, max: u64) -> Result<String, LoadErr> {
    String::from_utf8(read_bytes(root, rel, max)?).map_err(|_| LoadErr::NotText)
}

fn read_at(path: &Path, max: u64) -> Result<Vec<u8>, LoadErr> {
    // Looked at before opening: opening a FIFO would wait for a writer.
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(LoadErr::Io("not a file".into()));
    }
    let file = std::fs::File::open(path)?;
    if meta.len() > max {
        return Err(LoadErr::TooBig);
    }
    // The file may grow between the look and the read.
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(LoadErr::TooBig);
    }
    Ok(bytes)
}

fn text_at(path: &Path, max: u64) -> Result<String, LoadErr> {
    String::from_utf8(read_at(path, max)?).map_err(|_| LoadErr::NotText)
}

/// `dir` and `name` joined with `/`, `dir` being `""` for the repo root.
fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// A directory as given (`canvas/`, `./canvas`, ``) in the form paths are joined with.
fn tidy_dir(dir: &str) -> &str {
    let dir = dir.trim_end_matches(['/', '\\']);
    let dir = dir.strip_prefix("./").unwrap_or(dir);
    if dir == "." { "" } else { dir }
}

/// Everything a canvas is drawn from (D30). `file` is relative to the repo root; the canvas
/// directory is the one it is in. Its `templates/*.yaml` all go in (not deeper, by name, at
/// most `TEMPLATES_MAX`), and so does each template the document names by a path inside that
/// directory; a template file that is there but cannot go in is named in `unreadable` with the
/// reason, so it is not mistaken for missing (A3). Each text diagram is read from the repo, and
/// is `None` when it cannot be. A source that is not JSON is packed all the same: deriving and
/// `check` say what is wrong with it.
pub fn load(repo: &Path, file: &str) -> Result<Bundle, LoadErr> {
    let text = read_text(repo, file, FILE_MAX)?;
    let path = file.replace('\\', "/");
    let path = path.strip_prefix("./").unwrap_or(&path).to_string();
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    let doc = Canvas::parse(&text).ok();

    let mut templates = BTreeMap::new();
    let mut unreadable = BTreeMap::new();
    if let Ok(tdir) = inside(repo, &join(&dir, "templates")) {
        let mut names: Vec<String> = std::fs::read_dir(tdir)
            .map(|it| it.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
            .unwrap_or_default();
        names.retain(|n| n.ends_with(".yaml"));
        names.sort();
        for (i, name) in names.into_iter().enumerate() {
            let key = format!("templates/{name}");
            if i >= TEMPLATES_MAX {
                unreadable.insert(key, format!("模板太多，只读前 {TEMPLATES_MAX} 个"));
                continue;
            }
            match read_text(repo, &join(&dir, &key), FILE_MAX) {
                Ok(t) => templates.insert(key, t),
                Err(e) => unreadable.insert(key, reason(&e)),
            };
        }
    }
    let mut files = BTreeMap::new();
    let mut modified = BTreeMap::new();
    if let Some(doc) = &doc {
        for key in wanted_templates(doc) {
            if templates.contains_key(&key) || unreadable.contains_key(&key) {
                continue;
            }
            if escapes(&key) {
                unreadable.insert(key, reason(&LoadErr::Outside));
                continue;
            }
            match read_text(repo, &join(&dir, &key), FILE_MAX) {
                Ok(t) => templates.insert(key, t),
                // A missing one is `resolve`'s「没有叫 … 的模板」.
                Err(LoadErr::NotFound) => None,
                Err(e) => unreadable.insert(key, reason(&e)),
            };
        }
        for f in wanted_files(doc) {
            let got = inside(repo, &f).and_then(|p| Ok((text_at(&p, FILE_MAX)?, mtime(&p))));
            match got {
                Ok((t, m)) => {
                    files.insert(f.clone(), Some(t));
                    if let Some(m) = m {
                        modified.insert(f, m);
                    }
                }
                Err(_) => {
                    files.insert(f, None);
                }
            }
        }
    }
    Ok(Bundle { source: SourceFile { path, text }, templates, files, modified, unreadable })
}

fn mtime(path: &Path) -> Option<u64> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(t.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

/// The `*.canvas` files right in `canvas_dir` (not deeper), relative to the repo root, sorted.
pub fn canvases(repo: &Path, canvas_dir: &str) -> Vec<String> {
    let dir = tidy_dir(canvas_dir);
    let Ok(path) = inside(repo, if dir.is_empty() { "." } else { dir }) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(path) else { return Vec::new() };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".canvas"))
        .map(|n| join(dir, &n))
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::fs as stdfs;

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const ARCH: &str = "graph TD\n  hub --> service\n";

    /// The sample source plus a container drawing `docs/arch.mmd`.
    fn source_text() -> String {
        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        doc["nodes"].as_array_mut().unwrap().push(json!({
            "id": "c3", "type": "group", "x": 0, "y": 700, "width": 960, "height": 320, "label": "架构",
            "rapp": {"v": 1, "role": "frame", "template": "mermaid", "source": {"file": "docs/arch.mmd"}}
        }));
        serde_json::to_string_pretty(&doc).unwrap()
    }

    fn board() -> &'static str {
        crate::template::BUILTIN.iter().find(|(id, _)| *id == "board").unwrap().1
    }

    /// A fake repo: `canvas/progress.canvas`, `canvas/templates/board.yaml`, `docs/arch.mmd`.
    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        stdfs::create_dir_all(r.join("canvas/templates")).unwrap();
        stdfs::create_dir_all(r.join("docs")).unwrap();
        stdfs::write(r.join("canvas/progress.canvas"), source_text()).unwrap();
        stdfs::write(r.join("canvas/templates/board.yaml"), board()).unwrap();
        stdfs::write(r.join("docs/arch.mmd"), ARCH).unwrap();
        dir
    }

    #[test]
    fn load_gathers_the_files() {
        let dir = repo();
        let b = load(dir.path(), "canvas/progress.canvas").unwrap();
        assert_eq!(b.source.path, "canvas/progress.canvas");
        assert_eq!(b.source.text, source_text());
        assert_eq!(b.templates.keys().collect::<Vec<_>>(), ["templates/board.yaml"]);
        assert_eq!(b.templates["templates/board.yaml"], board());
        assert_eq!(b.files, [("docs/arch.mmd".to_string(), Some(ARCH.to_string()))].into());
        assert_eq!(b.modified.keys().collect::<Vec<_>>(), ["docs/arch.mmd"]);
        assert!(b.modified["docs/arch.mmd"] > 1_700_000_000);

        stdfs::remove_file(dir.path().join("docs/arch.mmd")).unwrap();
        let b = load(dir.path(), "canvas/progress.canvas").unwrap();
        assert_eq!(b.files["docs/arch.mmd"], None);
        assert!(b.modified.is_empty());
    }

    #[test]
    fn load_takes_templates_named_by_path() {
        let dir = repo();
        let r = dir.path();
        stdfs::create_dir_all(r.join("canvas/mine")).unwrap();
        stdfs::write(r.join("canvas/mine/burn.yaml"), "id: burn\n").unwrap();
        stdfs::write(r.join("outside.yaml"), "id: out\n").unwrap();
        let mut doc: Value = serde_json::from_str(&source_text()).unwrap();
        for (id, t) in [("p1", "mine/burn.yaml"), ("p2", "../outside.yaml"), ("p3", "gone.yaml")] {
            doc["nodes"].as_array_mut().unwrap().push(json!({
                "id": id, "type": "group", "x": 0, "y": 0, "width": 10, "height": 10,
                "rapp": {"v": 1, "role": "frame", "template": t, "source": {"gather": {}}}
            }));
        }
        stdfs::write(r.join("canvas/progress.canvas"), doc.to_string()).unwrap();
        let b = load(r, "canvas/progress.canvas").unwrap();
        assert_eq!(b.templates.keys().collect::<Vec<_>>(), ["mine/burn.yaml", "templates/board.yaml"]);
    }

    #[test]
    fn load_packs_a_source_that_is_not_json() {
        let dir = repo();
        stdfs::write(dir.path().join("canvas/progress.canvas"), "{ not json").unwrap();
        let b = load(dir.path(), "canvas/progress.canvas").unwrap();
        assert_eq!(b.source.text, "{ not json");
        assert_eq!(b.templates.keys().collect::<Vec<_>>(), ["templates/board.yaml"]);
        assert!(b.files.is_empty());
    }

    #[test]
    fn digest_changes_with_any_file() {
        let dir = repo();
        let r = dir.path();
        let first = load(r, "canvas/progress.canvas").unwrap().digest();
        assert_eq!(load(r, "canvas/progress.canvas").unwrap().digest(), first);

        stdfs::write(r.join("docs/arch.mmd"), ARCH.replace("hub", "hob")).unwrap();
        let after_file = load(r, "canvas/progress.canvas").unwrap().digest();
        assert_ne!(after_file, first);

        stdfs::write(r.join("canvas/templates/board.yaml"), board().replacen("board", "boarc", 1)).unwrap();
        assert_ne!(load(r, "canvas/progress.canvas").unwrap().digest(), after_file);
    }

    #[test]
    fn inside_refuses_escapes() {
        let dir = repo();
        let r = dir.path();
        for rel in ["../x", "/etc/hosts", "~/x", "C:\\x", "a/../../x", "docs\\..\\..\\x", "c:/x"] {
            assert_eq!(inside(r, rel), Err(LoadErr::Outside), "{rel}");
        }
        assert!(inside(r, "docs/arch.mmd").is_ok());
        assert_eq!(inside(r, "docs/none.md"), Err(LoadErr::NotFound));
        assert_eq!(read_text(r, "../x", FILE_MAX), Err(LoadErr::Outside));
        assert_eq!(read_text(r, "docs/arch.mmd", FILE_MAX).unwrap(), ARCH);
    }

    #[cfg(unix)]
    #[test]
    fn inside_refuses_a_link_out_of_the_repo() {
        let out = tempfile::tempdir().unwrap();
        stdfs::write(out.path().join("secret"), "s").unwrap();
        let dir = repo();
        let r = dir.path();
        std::os::unix::fs::symlink(out.path().join("secret"), r.join("docs/link")).unwrap();
        std::os::unix::fs::symlink(out.path(), r.join("away")).unwrap();
        assert_eq!(inside(r, "docs/link"), Err(LoadErr::Outside));
        assert_eq!(inside(r, "away/secret"), Err(LoadErr::Outside));
        // A link that stays in the repo is fine.
        std::os::unix::fs::symlink(r.join("docs/arch.mmd"), r.join("docs/same")).unwrap();
        assert!(inside(r, "docs/same").is_ok());
    }

    #[test]
    fn too_big_is_refused() {
        let dir = repo();
        let r = dir.path();
        stdfs::write(r.join("canvas/progress.canvas"), vec![b' '; FILE_MAX as usize + 1]).unwrap();
        assert_eq!(load(r, "canvas/progress.canvas"), Err(LoadErr::TooBig));
        assert_eq!(read_bytes(r, "docs/arch.mmd", 3), Err(LoadErr::TooBig));
    }

    #[test]
    fn not_text_is_refused() {
        let dir = repo();
        stdfs::write(dir.path().join("docs/bin"), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(read_text(dir.path(), "docs/bin", FILE_MAX), Err(LoadErr::NotText));
        assert_eq!(read_bytes(dir.path(), "docs/bin", FILE_MAX).unwrap(), [0xff, 0xfe, 0x00]);
    }

    #[test]
    fn canvases_lists_only_this_dir() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        stdfs::create_dir_all(r.join("canvas/sub")).unwrap();
        for f in ["canvas/b.canvas", "canvas/a.canvas", "canvas/sub/c.canvas", "canvas/x.txt"] {
            stdfs::write(r.join(f), "{}").unwrap();
        }
        assert_eq!(canvases(r, "canvas"), ["canvas/a.canvas", "canvas/b.canvas"]);
        assert_eq!(canvases(r, "canvas/"), ["canvas/a.canvas", "canvas/b.canvas"]);
        assert!(canvases(r, "none").is_empty());
        assert!(canvases(r, "../").is_empty());
    }

    fn resolve_board(b: &Bundle) -> Result<crate::template::Template, crate::template::TemplateErr> {
        crate::template::resolve("board", &b.templates, &b.unreadable, &serde_json::Map::new())
    }

    #[test]
    fn unreadable_templates_are_named_not_dropped() {
        let dir = repo();
        let r = dir.path();
        let p = "canvas/progress.canvas";
        assert!(resolve_board(&load(r, p).unwrap()).is_ok());

        let mut big = board().to_string();
        big.push_str(&format!("# {}\n", "x".repeat(300 * 1024)));
        stdfs::write(r.join("canvas/templates/board.yaml"), big).unwrap();
        let b = load(r, p).unwrap();
        assert!(b.templates.is_empty());
        assert_eq!(b.unreadable["templates/board.yaml"], "超过 256 KiB");
        let e = resolve_board(&b).unwrap_err();
        assert_eq!(e.file, "templates/board.yaml");
        assert!(e.why.contains("超过"), "{e}");

        stdfs::write(r.join("canvas/templates/board.yaml"), [0xff, 0xfe, b'\n']).unwrap();
        let b = load(r, p).unwrap();
        assert_eq!(b.unreadable["templates/board.yaml"], "不是文字");
        assert!(resolve_board(&b).unwrap_err().why.contains("不是文字"));
    }

    #[test]
    fn templates_past_the_limit_are_named() {
        let dir = repo();
        let r = dir.path();
        for i in 0..TEMPLATES_MAX {
            stdfs::write(r.join(format!("canvas/templates/a{i:02}.yaml")), "id: a\n").unwrap();
        }
        let b = load(r, "canvas/progress.canvas").unwrap();
        assert_eq!(b.templates.len(), TEMPLATES_MAX);
        assert!(!b.templates.contains_key("templates/board.yaml"));
        assert_eq!(b.unreadable["templates/board.yaml"], "模板太多，只读前 50 个");
        assert!(resolve_board(&b).is_err());
    }

    #[test]
    fn unreadable_template_named_by_path() {
        let dir = repo();
        let r = dir.path();
        stdfs::create_dir_all(r.join("canvas/mine")).unwrap();
        stdfs::write(r.join("canvas/mine/burn.yaml"), [0xff, 0xfe]).unwrap();
        let mut doc: Value = serde_json::from_str(&source_text()).unwrap();
        doc["nodes"].as_array_mut().unwrap().push(json!({
            "id": "p1", "type": "group", "x": 0, "y": 0, "width": 10, "height": 10,
            "rapp": {"v": 1, "role": "frame", "template": "mine/burn.yaml", "source": {"gather": {}}}
        }));
        stdfs::write(r.join("canvas/progress.canvas"), doc.to_string()).unwrap();
        let b = load(r, "canvas/progress.canvas").unwrap();
        assert_eq!(b.unreadable, [("mine/burn.yaml".to_string(), "不是文字".to_string())].into());
    }

    #[test]
    fn only_plain_files_are_read() {
        let dir = repo();
        let r = dir.path();
        assert!(matches!(read_bytes(r, "docs", FILE_MAX), Err(LoadErr::Io(_))));
    }

    /// A FIFO would block an `open` until someone writes to it; it is refused before that.
    #[cfg(unix)]
    #[test]
    fn a_fifo_is_refused_without_waiting() {
        let dir = repo();
        let r = dir.path();
        let made = std::process::Command::new("mkfifo").arg(r.join("docs/pipe")).status().unwrap();
        assert!(made.success());
        assert!(matches!(read_bytes(r, "docs/pipe", FILE_MAX), Err(LoadErr::Io(_))));
    }

    #[test]
    fn error_words() {
        let words: Vec<_> = [LoadErr::Outside, LoadErr::NotFound, LoadErr::TooBig, LoadErr::NotText, LoadErr::Io("x".into())]
            .iter()
            .map(LoadErr::word)
            .collect();
        assert_eq!(words, ["outside", "not_found", "too_big", "not_text", "io"]);
    }
}
