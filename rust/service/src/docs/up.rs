//! The pieces of a whole document that a command hands over before its `doc_put` (step 3 spec §5.2): one line of a request
//! holds 64 KB at most, a document 2 MB. They wait in `docs/up/<up>/`, one file for each, named after where it begins, until
//! the `doc_put` takes them, or 10 minutes went by with none.

use super::put::good_name;
use super::watch::{Shared, MAX_BYTES};
use rapp_net::line::{err, ok};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The most text of one piece the command sends; what comes may be a little longer.
pub const PIECE: usize = 48 * 1024;
/// The most a piece may be, in bytes: what fits in one line with all around it.
const MOST: usize = 60 * 1024;
/// Pieces nobody added to for so long are thrown away.
const KEEP: Duration = Duration::from_secs(10 * 60);
/// The most all of them may be together.
const ALL: u64 = 20 * 1024 * 1024;
/// What `doc_put` says of pieces that do not make what it says the whole is.
pub const PIECES: &str = "pieces";

impl Shared {
    fn up_dir(&self) -> PathBuf {
        self.store.dir().join("up")
    }

    /// `doc_up`: keeps the piece `text` of the hand-over `up` that begins at byte `at`. The same again is answered the
    /// same: how many bytes there are so far.
    pub(super) fn up_piece(&self, up: &str, at: u64, text: &str) -> Value {
        if !good_name(up) || text.is_empty() || text.len() > MOST || at.saturating_add(text.len() as u64) > MAX_BYTES {
            return err("bad_args");
        }
        self.sweep_up();
        let dir = self.up_dir().join(up);
        let file = dir.join(format!("{at:010}"));
        let same = std::fs::read(&file).is_ok_and(|b| b == text.as_bytes());
        if !same {
            if bytes_in(&self.up_dir()) + text.len() as u64 > ALL {
                return err("full");
            }
            if self.store.save(&file, text.as_bytes(), false).is_err() {
                return err("full");
            }
        }
        let have: u64 = pieces(&dir).iter().map(|(_, len, _)| len).sum();
        ok(json!({"have": have}))
    }

    /// The whole of the hand-over `up`, when its pieces make `size` bytes with that `rev`, one after the other; else the
    /// refusal (`bad_args` with `why`: the command sends them all again).
    pub(super) fn up_whole(&self, up: &str, size: u64, rev: &str) -> Result<Vec<u8>, Value> {
        let no = || Err(json!({"ok": false, "error": "bad_args", "why": PIECES}));
        if !good_name(up) || size > MAX_BYTES {
            return no();
        }
        let dir = self.up_dir().join(up);
        let mut all = Vec::with_capacity(size as usize);
        for (at, _, path) in pieces(&dir) {
            if at != all.len() as u64 {
                return no();
            }
            match std::fs::read(&path) {
                Ok(b) => all.extend_from_slice(&b),
                Err(_) => return no(),
            }
        }
        if all.len() as u64 != size || rapp_docs::rev(&all) != rev {
            return no();
        }
        Ok(all)
    }

    /// The hand-over `up` was taken: its pieces are not needed any more.
    pub(super) fn up_done(&self, up: &str) {
        if good_name(up) {
            let _ = std::fs::remove_dir_all(self.up_dir().join(up));
        }
    }

    /// Throws away the hand-overs that nobody added to for [KEEP].
    fn sweep_up(&self) {
        let Ok(dirs) = std::fs::read_dir(self.up_dir()) else { return };
        for d in dirs.flatten() {
            let last = pieces(&d.path()).iter().filter_map(|(_, _, p)| p.metadata().ok()?.modified().ok()).max();
            let last = last.or_else(|| d.metadata().ok()?.modified().ok());
            if last.is_none_or(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > KEEP)) {
                let _ = std::fs::remove_dir_all(d.path());
            }
        }
    }
}

/// The pieces in `dir`: where each begins, how long it is, and its file, in order.
fn pieces(dir: &Path) -> Vec<(u64, u64, PathBuf)> {
    let mut out: Vec<(u64, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.metadata().ok()?.len(), e.path())))
        .collect();
    out.sort();
    out
}

fn bytes_in(dir: &Path) -> u64 {
    let dirs = std::fs::read_dir(dir).into_iter().flatten().flatten();
    dirs.map(|d| pieces(&d.path()).iter().map(|(_, len, _)| len).sum::<u64>()).sum()
}

#[cfg(test)]
mod tests {
    use super::super::write::tests::ready;
    use super::super::Docs;
    use super::*;

    fn docs() -> (Docs, tempfile::TempDir) {
        let home = tempfile::tempdir().unwrap();
        let docs = Docs::new(home.path());
        ready(&docs);
        (docs, home)
    }

    #[test]
    fn pieces_make_the_whole() {
        let (d, _home) = docs();
        let s = &d.shared;
        let text = "一二三".repeat(10_000);
        let cut = text.char_indices().map(|(i, _)| i).find(|i| *i >= PIECE).unwrap();
        let (a, b) = text.split_at(cut);
        assert_eq!(s.up_piece("u_1", 0, a), ok(json!({"have": a.len()})));
        // The same again.
        assert_eq!(s.up_piece("u_1", 0, a), ok(json!({"have": a.len()})));
        assert_eq!(s.up_piece("u_1", cut as u64, b), ok(json!({"have": text.len()})));
        let rev = rapp_docs::rev(text.as_bytes());
        assert_eq!(s.up_whole("u_1", text.len() as u64, &rev).unwrap(), text.as_bytes());
        // Not what it says.
        let bad = json!({"ok": false, "error": "bad_args", "why": "pieces"});
        assert_eq!(s.up_whole("u_1", text.len() as u64 - 1, &rev).unwrap_err(), bad);
        assert_eq!(s.up_whole("u_1", text.len() as u64, &rapp_docs::rev(b"x")).unwrap_err(), bad);
        assert_eq!(s.up_whole("u_2", 1, &rapp_docs::rev(b"x")).unwrap_err(), bad);
        // Nothing at all is a whole too: an empty document.
        assert_eq!(s.up_whole("u_2", 0, &rapp_docs::rev(b"")).unwrap(), b"");
        // A gap.
        s.up_piece("u_3", 0, "abc");
        s.up_piece("u_3", 4, "e");
        assert_eq!(s.up_whole("u_3", 5, &rapp_docs::rev(b"abcde")).unwrap_err(), bad);
        s.up_done("u_1");
        assert_eq!(s.up_whole("u_1", text.len() as u64, &rev).unwrap_err(), bad);
    }

    #[test]
    fn what_is_too_much_is_refused() {
        let (d, _home) = docs();
        let s = &d.shared;
        let bad = err("bad_args");
        for (up, at, text) in [("../x", 0, "a"), ("", 0, "a"), ("u", 0, ""), ("u", MAX_BYTES, "a")] {
            assert_eq!(s.up_piece(up, at, text), bad, "{up} {at}");
        }
        assert_eq!(s.up_piece("u", 0, &"x".repeat(MOST + 1)), bad);
        // Twenty megabytes at most, of all of them.
        let piece = "x".repeat(MOST);
        let mut full = false;
        'all: for u in 0..400 {
            for i in 0..34u64 {
                let r = s.up_piece(&format!("u{u}"), i * MOST as u64, &piece);
                if r == err("full") {
                    full = true;
                    break 'all;
                }
                assert_eq!(r["ok"], true, "{r}");
            }
        }
        assert!(full && bytes_in(&s.up_dir()) <= ALL);
    }

    #[test]
    fn old_ones_go() {
        let (d, _home) = docs();
        let s = &d.shared;
        s.up_piece("u_old", 0, "abc");
        let file = s.up_dir().join("u_old").join(format!("{:010}", 0));
        let long_ago = SystemTime::now() - KEEP - Duration::from_secs(5);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(long_ago).unwrap();
        s.up_piece("u_new", 0, "x");
        assert!(!s.up_dir().join("u_old").exists() && s.up_dir().join("u_new").exists());
    }
}
