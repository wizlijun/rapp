//! The documents read by name only (`hfb-…`, the pieces of pictures), each in a file of its own: `prefs-pieces/<name>.json`,
//! `{"at","data"}`. `prefs.json` is written whole about a second after any change; with the pictures in it every changed
//! setting would write them all again (round table data spec 2026-12-31 §4: 图存成文件).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::json;

use super::Doc;
use crate::disk;

#[derive(Default)]
pub(super) struct Pieces {
    /// None without a data directory: they are then kept in `mem`.
    dir: Option<PathBuf>,
    mem: BTreeMap<String, Doc>,
}

fn file_of(name: &str) -> String {
    format!("{name}.json")
}

impl Pieces {
    pub(super) fn open(dir: Option<PathBuf>) -> Pieces {
        Pieces { dir, mem: BTreeMap::new() }
    }

    /// One piece; none when it was never written. A file that is not one is moved aside (and is none). Err: the kind of
    /// error it cannot be read for.
    pub(super) fn get(&self, name: &str) -> Result<Option<Doc>, String> {
        let Some(dir) = &self.dir else { return Ok(self.mem.get(name).cloned()) };
        let file = file_of(name);
        let Some(bytes) = disk::read(dir, &file)? else { return Ok(None) };
        let doc = serde_json::from_slice(&bytes).ok();
        if doc.is_none() {
            disk::move_aside(dir, &file);
        }
        Ok(doc)
    }

    /// Writes one piece; it is on disk when this comes back.
    pub(super) fn put(&mut self, name: &str, doc: &Doc) -> std::io::Result<()> {
        match &self.dir {
            Some(dir) => disk::write(dir, &file_of(name), &serde_json::to_vec(doc)?).map(|_| ()),
            None => {
                self.mem.insert(name.to_string(), doc.clone());
                Ok(())
            }
        }
    }

    /// What is kept in memory, serialized.
    pub(super) fn mem_size(&self) -> u64 {
        if self.mem.is_empty() { 0 } else { json!(self.mem).to_string().len() as u64 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_is_a_file_and_a_broken_one_is_moved_aside() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("prefs-pieces");
        let mut p = Pieces::open(Some(dir.clone()));
        assert_eq!(p.get("hfb-a-0"), Ok(None));
        let doc = Doc { at: 5, data: json!({"data": "QUJD"}) };
        p.put("hfb-a-0", &doc).unwrap();
        assert_eq!(Pieces::open(Some(dir.clone())).get("hfb-a-0"), Ok(Some(doc)));
        std::fs::write(dir.join("hfb-a-0.json"), "{half").unwrap();
        assert_eq!(p.get("hfb-a-0"), Ok(None));
        assert!(dir.join("hfb-a-0.json.bad").exists());
        assert_eq!(p.mem_size(), 0);
    }

    #[test]
    fn without_a_directory_they_are_in_memory() {
        let mut p = Pieces::open(None);
        let doc = Doc { at: 5, data: json!(1) };
        p.put("hfb-a-0", &doc).unwrap();
        assert_eq!(p.get("hfb-a-0"), Ok(Some(doc)));
        assert!(p.mem_size() > 0);
    }
}
