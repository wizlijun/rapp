//! The one check every read request passes (spec §4.4, rows 2 to 6). Row 1, "this device allows terminals", is checked elsewhere.

use super::grants::{Grant, How};
use std::path::{Component, Path, PathBuf};

/// Why a read is refused. The strings are the wire errors.
#[allow(dead_code)] // The reads of other devices (the next tasks) give the rest.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refuse { NoSession, NotHandedOver, Denied, Gone, NeedsAPerson }

impl Refuse {
    pub fn as_str(self) -> &'static str {
        match self {
            Refuse::NoSession => "no session",
            Refuse::NotHandedOver => "not handed over",
            Refuse::Denied => "denied",
            Refuse::Gone => "gone",
            Refuse::NeedsAPerson => "needs a person",
        }
    }
}

#[allow(dead_code)] // Until other devices can read.
pub struct Ask<'a> {
    /// The session is still running.
    pub alive: bool,
    pub grants: &'a [Grant],
    pub path: &'a Path,
    /// A person asked from a screen (not a command).
    pub ui: bool,
    pub home: &'a Path,
    pub data: &'a Path,
}

/// Drops `.` and resolves `..` by text only (for a path that no longer resolves).
pub(super) fn lexical(p: &Path) -> PathBuf {
    let mut o = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => { if !o.pop() { o.push(c); } }
            c => o.push(c),
        }
    }
    o
}

/// `p` (already lexical) with its nearest existing ancestor canonicalized: where a deleted file's links led.
pub(super) fn nearest(p: &Path) -> PathBuf {
    for anc in p.ancestors() {
        if let Ok(c) = std::fs::canonicalize(anc) { return c.join(p.strip_prefix(anc).unwrap_or(Path::new(""))); }
    }
    p.to_path_buf()
}

/// The canonical path to open, or why not. Checks in the order of spec §4.4, rows 2 to 6.
#[allow(dead_code)] // Until other devices can read.
pub fn may_read(a: &Ask) -> Result<PathBuf, Refuse> {
    if !a.alive { return Err(Refuse::NoSession); }
    let canon = match std::fs::canonicalize(a.path) {
        Ok(c) => c,
        // Gone: it can only be told from "never handed over" by the list. Never more than `Gone` comes out of here.
        Err(_) => {
            let l = lexical(a.path);
            let near = nearest(&l);
            let hit = [&l, &near].into_iter().find(|p| a.grants.iter().any(|g| &g.path == *p));
            return Err(match hit {
                Some(p) if denied(p, a.home, a.data) => Refuse::Denied,
                Some(_) => Refuse::Gone,
                None => Refuse::NotHandedOver,
            });
        }
    };
    let g = a.grants.iter().find(|g| g.path == canon).ok_or(Refuse::NotHandedOver)?;
    if denied(&canon, a.home, a.data) { return Err(Refuse::Denied); }
    if !std::fs::metadata(&canon).map(|m| m.is_file()).unwrap_or(false) { return Err(Refuse::Gone); }
    if g.how == How::Screen && !g.ok && !a.ui { return Err(Refuse::NeedsAPerson); }
    Ok(canon)
}

/// Whether `a` is `b` or under it, by path components; case-blind where the file system is.
fn under(a: &Path, b: &Path) -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        let (mut x, mut y) = (a.components(), b.components());
        loop {
            match (x.next(), y.next()) {
                (_, None) => return true,
                (None, Some(_)) => return false,
                (Some(p), Some(q)) => {
                    if p.as_os_str().to_string_lossy().to_lowercase() != q.as_os_str().to_string_lossy().to_lowercase() { return false; }
                }
            }
        }
    } else { a.starts_with(b) }
}

/// Whether `canon` is under one of the five places of the deny list.
/// Each place is compared as written, under its canonicalized parent, and fully canonicalized,
/// so links in home, the data dir or the place itself cannot hide it.
/// On unix a place that exists is also matched by identity (device, inode) against `canon` and each of its
/// ancestors, which catches aliases that differ only in text (macOS `/System/Volumes/Data/…`).
pub fn denied(canon: &Path, home: &Path, data: &Path) -> bool {
    let places = [data.join("local"), home.join(".ssh"), home.join(".gnupg"), home.join(".aws"), home.join(".rapp")];
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let ids: Vec<(u64, u64)> = places.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| (m.dev(), m.ino())).collect();
        if canon.ancestors().filter_map(|x| std::fs::metadata(x).ok()).any(|m| ids.contains(&(m.dev(), m.ino()))) { return true; }
    }
    places.iter().any(|p| {
        let mut forms = vec![p.clone()];
        if let (Some(par), Some(name)) = (p.parent().and_then(|x| std::fs::canonicalize(x).ok()), p.file_name()) { forms.push(par.join(name)); }
        if let Ok(c) = std::fs::canonicalize(p) { forms.push(c); }
        forms.iter().any(|f| under(canon, f))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Env { _t: tempfile::TempDir, root: PathBuf, home: PathBuf, data: PathBuf }

    fn env() -> Env {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (home, data) = (root.join("home"), root.join("data"));
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::create_dir_all(data.join("local")).unwrap();
        fs::create_dir_all(root.join("d")).unwrap();
        fs::write(root.join("d/a.md"), "x").unwrap();
        Env { _t: t, root, home, data }
    }

    fn grant(p: PathBuf, how: How, ok: bool) -> Grant { Grant { path: p, how, by: "t".into(), at: 1, seen: None, ok } }

    fn run(e: &Env, alive: bool, grants: &[Grant], path: &Path, ui: bool) -> Result<PathBuf, Refuse> {
        may_read(&Ask { alive, grants, path, ui, home: &e.home, data: &e.data })
    }

    #[test]
    fn may_read_table() {
        let e = env();
        let a = e.root.join("d/a.md");
        let said = [grant(a.clone(), How::Said, false)];
        // 1 no session
        assert_eq!(run(&e, false, &said, &a, false), Err(Refuse::NoSession));
        // 2 not in the list
        assert_eq!(run(&e, true, &[], &a, false), Err(Refuse::NotHandedOver));
        // 3 dot-dot resolves
        fs::create_dir_all(e.root.join("d/x")).unwrap();
        assert_eq!(run(&e, true, &said, &e.root.join("d/x/../a.md"), false), Ok(a.clone()));
        // 4 link into .ssh: see link_into_ssh_is_denied
        // 5 under data/local
        let l = e.data.join("local/ipc.token");
        fs::write(&l, "x").unwrap();
        assert_eq!(run(&e, true, &[grant(l.clone(), How::Said, false)], &l, false), Err(Refuse::Denied));
        // 6 deleted
        let gone = e.root.join("d/gone.md");
        fs::write(&gone, "x").unwrap();
        let gg = [grant(gone.clone(), How::Said, false)];
        fs::remove_file(&gone).unwrap();
        assert_eq!(run(&e, true, &gg, &gone, false), Err(Refuse::Gone));
        // 7 directory
        let dir = e.root.join("d");
        assert_eq!(run(&e, true, &[grant(dir.clone(), How::Said, false)], &dir, false), Err(Refuse::Gone));
        // 8-11 screen
        let sc = |ok| [grant(a.clone(), How::Screen, ok)];
        assert_eq!(run(&e, true, &sc(false), &a, false), Err(Refuse::NeedsAPerson));
        assert_eq!(run(&e, true, &sc(false), &a, true), Ok(a.clone()));
        assert_eq!(run(&e, true, &sc(true), &a, false), Ok(a.clone()));
        assert_eq!(run(&e, true, &said, &a, false), Ok(a.clone()));
    }

    #[test]
    fn missing_file_with_dot_dot_still_gone_when_listed() {
        let e = env();
        let a = e.root.join("d/none.md");
        assert_eq!(run(&e, true, &[grant(a.clone(), How::Said, false)], &e.root.join("d/x/../none.md"), false), Err(Refuse::Gone));
        assert_eq!(run(&e, true, &[], &a, false), Err(Refuse::NotHandedOver));
    }

    #[test]
    fn deleted_file_in_a_denied_place_is_denied_not_gone() {
        let e = env();
        let p = e.home.join(".ssh/gone");
        assert_eq!(run(&e, true, &[grant(p.clone(), How::Said, false)], &p, false), Err(Refuse::Denied));
    }

    #[cfg(unix)]
    #[test]
    fn deleted_file_asked_through_a_linked_parent_is_gone() {
        let e = env();
        let lnk = e.root.join("lnk");
        std::os::unix::fs::symlink(e.root.join("d"), &lnk).unwrap();
        let listed = e.root.join("d/gone.md");
        assert_eq!(run(&e, true, &[grant(listed, How::Said, false)], &lnk.join("gone.md"), false), Err(Refuse::Gone));
        assert_eq!(run(&e, true, &[], &lnk.join("gone.md"), false), Err(Refuse::NotHandedOver));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn denied_through_the_firmlink_alias() {
        let e = env();
        let id = e.home.join(".ssh/id");
        fs::write(&id, "k").unwrap();
        let alias = PathBuf::from("/System/Volumes/Data").join(id.strip_prefix("/").unwrap());
        assert!(alias.exists(), "the alias must exist or this test proves nothing");
        let canon = fs::canonicalize(&alias).unwrap();
        assert!(denied(&canon, &e.home, &e.data));
        assert_eq!(run(&e, true, &[grant(canon, How::Said, false)], &alias, false), Err(Refuse::Denied));
    }

    #[cfg(unix)]
    #[test]
    fn link_into_ssh_is_denied() {
        use std::os::unix::fs::symlink;
        let e = env();
        let id = e.home.join(".ssh/id");
        fs::write(&id, "k").unwrap();
        let link = e.root.join("d/link");
        symlink(&id, &link).unwrap();
        // The grant holds the resolved target, the request comes through the link.
        assert_eq!(run(&e, true, &[grant(id.clone(), How::Said, false)], &link, false), Err(Refuse::Denied));
    }

    #[cfg(unix)]
    #[test]
    fn listed_file_replaced_by_a_link_elsewhere_is_not_handed_over() {
        use std::os::unix::fs::symlink;
        let e = env();
        let a = e.root.join("d/a.md");
        let other = e.root.join("d/other.md");
        fs::write(&other, "o").unwrap();
        let g = [grant(a.clone(), How::Said, false)];
        fs::remove_file(&a).unwrap();
        symlink(&other, &a).unwrap();
        assert_eq!(run(&e, true, &g, &a, false), Err(Refuse::NotHandedOver));
    }

    #[test]
    fn denied_compares_by_components() {
        let e = env();
        fs::write(e.home.join(".ssh/id"), "k").unwrap();
        assert!(denied(&e.home.join(".ssh/id"), &e.home, &e.data));
        assert!(denied(&e.home.join(".ssh"), &e.home, &e.data));
        assert!(!denied(&e.home.join(".sshx/id"), &e.home, &e.data));
        assert!(!denied(&e.data.join("localx/f"), &e.home, &e.data));
        assert!(denied(&e.data.join("local/f"), &e.home, &e.data));
        for p in [".gnupg", ".aws", ".rapp"] { assert!(denied(&e.home.join(p).join("f"), &e.home, &e.data)); }
        assert!(!denied(&e.root.join("d/a.md"), &e.home, &e.data));
    }

    #[cfg(unix)]
    #[test]
    fn denied_through_links_in_home_data_and_the_place() {
        use std::os::unix::fs::symlink;
        let e = env();
        // A link-ed home and data dir.
        let (lh, ld) = (e.root.join("lhome"), e.root.join("ldata"));
        symlink(&e.home, &lh).unwrap();
        symlink(&e.data, &ld).unwrap();
        fs::write(e.home.join(".ssh/id"), "k").unwrap();
        fs::write(e.data.join("local/t"), "k").unwrap();
        assert!(denied(&e.home.join(".ssh/id"), &lh, &ld));
        assert!(denied(&e.data.join("local/t"), &lh, &ld));
        // A denied place that is itself a link.
        let dot = e.root.join("dotfiles/ssh");
        fs::create_dir_all(&dot).unwrap();
        fs::write(dot.join("k"), "k").unwrap();
        let h2 = e.root.join("home2");
        fs::create_dir_all(&h2).unwrap();
        symlink(&dot, h2.join(".ssh")).unwrap();
        assert!(denied(&dot.join("k"), &h2, &e.data));
        assert!(denied(&h2.join(".ssh/k"), &h2, &e.data));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn denied_ignores_case_on_macos() {
        let e = env();
        fs::write(e.home.join(".ssh/id"), "k").unwrap();
        let p = e.home.join(".SSH/id");
        if let Ok(c) = fs::canonicalize(&p) { assert!(denied(&c, &e.home, &e.data)); }
        assert!(denied(&p, &e.home, &e.data));
    }
}
