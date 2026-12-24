//! Live documents (spec 2026-12-21-rapp-live-doc-design, §3, §5.3): what a version of a document is called, the lines of
//! its log, and which versions stay. Only computes: it reads and writes no file and asks nobody.

pub mod anchor;
pub mod diff;
pub mod edit;
pub mod log;
pub mod marks;
pub mod merge;
pub mod note;
pub mod prune;

use sha2::{Digest, Sha256};

/// The check value of a document's content: sha256 of its raw bytes, 64 lowercase hex digits. The same content has the
/// same one, whatever its size, times or name.
pub fn rev(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The id of the document at `path` (links followed) on its device: `d_` and 16 hex digits.
pub fn doc_id(path: &str) -> String {
    format!("d_{}", &rev(path.as_bytes())[..16])
}

/// Whether `text` has the marks Git leaves in a file it could not merge: at the start of a line `<<<<<<< `, then a line
/// that is `=======`, then `>>>>>>> `. One alone is not enough: `=======` is also the underline of a heading.
pub fn has_conflict_marks(text: &str) -> bool {
    let mut found = 0;
    for line in text.lines() {
        let next = match found {
            0 => line.starts_with("<<<<<<< "),
            1 => line == "=======",
            _ => line.starts_with(">>>>>>> "),
        };
        if next {
            found += 1;
        }
        if found == 3 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rev_is_sha256_of_the_bytes() {
        assert_eq!(rev(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_ne!(rev(b"a\n"), rev(b"a\r\n"));
    }

    #[test]
    fn a_doc_id_is_short_and_goes_by_the_path() {
        let id = doc_id("/Users/x/a.md");
        assert!(id.starts_with("d_") && id.len() == 18 && id[2..].bytes().all(|b| b.is_ascii_hexdigit()), "{id}");
        assert_eq!(id, doc_id("/Users/x/a.md"));
        assert_ne!(id, doc_id("/Users/x/b.md"));
    }

    #[test]
    fn conflict_marks_need_all_three_in_order() {
        assert!(has_conflict_marks("a\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> other\nb\n"));
        assert!(has_conflict_marks("<<<<<<< HEAD\r\nx\r\n=======\r\ny\r\n>>>>>>> other\r\n"));
        // The underline of a heading.
        assert!(!has_conflict_marks("Title\n=======\ntext\n"));
        assert!(!has_conflict_marks("  <<<<<<< HEAD\n  =======\n  >>>>>>> other\n"));
        assert!(!has_conflict_marks(">>>>>>> other\n=======\n<<<<<<< HEAD\n"));
    }
}
