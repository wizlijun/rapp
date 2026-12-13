//! The files a canvas is drawn from, in one package (canvas spec §9, D27, D30): the source
//! document, the canvas directory's templates and the text diagrams its containers name. The
//! hub's `canvas_derive` takes it and the file channel sends it; its digest says whether
//! anything changed since the last fetch.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::doc::{frame_of, Canvas, Frame, Source};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SourceFile {
    /// Relative to the repo root, with `/`.
    pub path: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bundle {
    pub source: SourceFile,
    /// Template files by path relative to the canvas directory (`templates/board.yaml`).
    pub templates: BTreeMap<String, String>,
    /// Text diagrams by `source.file` as written; `None` when there is no such file.
    pub files: BTreeMap<String, Option<String>>,
    /// The same keys as `files`: when each file was last changed, in Unix seconds. Filled when
    /// read from disk.
    #[serde(default)]
    pub modified: BTreeMap<String, u64>,
    /// Template files that are there but could not be packed, keyed as in `templates`, with a
    /// short reason (`超过 256 KiB`). `template::resolve` reports them rather than fall back to
    /// the built-in template of the same id (A3).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unreadable: BTreeMap<String, String>,
}

impl Bundle {
    /// The sha256 of the package's JSON, 64 lower-case hex digits. The maps are ordered, so the
    /// same files give the same digest.
    pub fn digest(&self) -> String {
        let json = serde_json::to_vec(self).expect("a bundle is plain JSON");
        format!("{:x}", Sha256::digest(&json))
    }
}

/// Every `source.file` of the document's containers, once each, sorted.
pub fn wanted_files(source: &Canvas) -> Vec<String> {
    let files: BTreeSet<String> = frames(source)
        .filter_map(|f| match f.source {
            Source::File(path) => Some(path),
            Source::Gather(_) => None,
        })
        .collect();
    files.into_iter().collect()
}

/// Every container `template` that is a path (has a `/` or ends in `.yaml`, A6), once each,
/// sorted.
pub fn wanted_templates(source: &Canvas) -> Vec<String> {
    let paths: BTreeSet<String> =
        frames(source).map(|f| f.template).filter(|t| t.contains('/') || t.ends_with(".yaml")).collect();
    paths.into_iter().collect()
}

/// The containers that read right; a broken one is `check`'s to report.
fn frames(source: &Canvas) -> impl Iterator<Item = Frame> + '_ {
    source.nodes.iter().filter_map(|n| frame_of(n).ok().flatten())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");

    fn frame(id: &str, template: &str, source: Value) -> Value {
        json!({"id": id, "type": "group", "x": 0, "y": 0, "width": 10, "height": 10,
               "rapp": {"v": 1, "role": "frame", "template": template, "source": source}})
    }

    #[test]
    fn wanted_lists_file_sources_and_template_paths() {
        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        let nodes = doc["nodes"].as_array_mut().unwrap();
        nodes.push(frame("d1", "mermaid", json!({"file": "docs/b.mmd"})));
        nodes.push(frame("d2", "mermaid", json!({"file": "docs/a.mmd"})));
        nodes.push(frame("d3", "mermaid", json!({"file": "docs/b.mmd"})));
        nodes.push(frame("p1", "mine/burn.yaml", json!({"gather": {}})));
        nodes.push(frame("p2", "extra.yaml", json!({"gather": {}})));
        nodes.push(frame("p3", "mine/burn.yaml", json!({"gather": {}})));
        let canvas = Canvas::parse(&doc.to_string()).unwrap();
        assert_eq!(wanted_files(&canvas), ["docs/a.mmd", "docs/b.mmd"]);
        // `lanes` and `board` are ids, `mermaid` is the reserved name: none of them is a path.
        assert_eq!(wanted_templates(&canvas), ["extra.yaml", "mine/burn.yaml"]);
    }

    fn sample() -> Bundle {
        Bundle {
            source: SourceFile { path: "canvas/progress.canvas".into(), text: SOURCE.into() },
            templates: [("templates/board.yaml".to_string(), "id: board\n".to_string())].into(),
            files: [("docs/arch.mmd".to_string(), Some("graph TD\n".to_string())), ("docs/gone.mmd".to_string(), None)]
                .into(),
            modified: [("docs/arch.mmd".to_string(), 1_765_000_000)].into(),
            unreadable: BTreeMap::new(),
        }
    }

    #[test]
    fn bundle_json_shape() {
        let b = sample();
        let v = serde_json::to_value(&b).unwrap();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        // The plan's three keys, and `modified` added when plan B was reviewed.
        assert_eq!(keys, ["files", "modified", "source", "templates"]);
        assert_eq!(v["source"], json!({"path": "canvas/progress.canvas", "text": SOURCE}));
        assert_eq!(v["files"]["docs/gone.mmd"], Value::Null);
        let back: Bundle = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(back, b);
        // A sender that does not know `modified` yet.
        let mut old = v;
        old.as_object_mut().unwrap().remove("modified");
        let back: Bundle = serde_json::from_value(old).unwrap();
        assert!(back.modified.is_empty());

        // `unreadable` is written only when there is something in it.
        let mut with = b.clone();
        with.unreadable.insert("templates/board.yaml".into(), "超过 256 KiB".into());
        let v = serde_json::to_value(&with).unwrap();
        assert_eq!(v["unreadable"], json!({"templates/board.yaml": "超过 256 KiB"}));
        assert_eq!(serde_json::from_value::<Bundle>(v).unwrap(), with);
    }

    #[test]
    fn digest_is_sha256_hex_of_the_json() {
        let b = sample();
        let d = b.digest();
        assert_eq!(d.len(), 64);
        assert!(d.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
        assert_eq!(d, b.clone().digest());
        let mut other = b.clone();
        other.modified.insert("docs/arch.mmd".into(), 1_765_000_001);
        assert_ne!(other.digest(), d);
        let mut other = b.clone();
        other.unreadable.insert("templates/x.yaml".into(), "不是文字".into());
        assert_ne!(other.digest(), d);
    }
}
