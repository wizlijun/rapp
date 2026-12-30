//! The one check every read request passes (spec §4.4, rows 2 to 6). Row 1, "this device allows terminals", is checked elsewhere.

use super::grants::{Grant, How};
use std::path::{Component, Path, PathBuf};

/// Why a read is refused. The strings are the wire errors.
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
pub(crate) fn lexical(p: &Path) -> PathBuf {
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
pub(crate) fn nearest(p: &Path) -> PathBuf {
    for anc in p.ancestors() {
        if let Ok(c) = std::fs::canonicalize(anc) { return c.join(p.strip_prefix(anc).unwrap_or(Path::new(""))); }
    }
    p.to_path_buf()
}

/// The canonical path to open, or why not. Checks in the order of spec §4.4, rows 2 to 6.
pub fn may_read(a: &Ask) -> Result<PathBuf, Refuse> {
    if !a.alive { return Err(Refuse::NoSession); }
    let canon = match std::fs::canonicalize(a.path) {
        Ok(c) => c,
        // Gone: it can only be told from "never handed over" by the list. Never more than `Gone` comes out of here.
        Err(_) => {
            let l = lexical(a.path);
            let near = nearest(&l);
            let hit = [&l, &near].into_iter().find(|p| file_item(a.grants, p).is_some() || in_opened_folder(a, p));
            return Err(match hit {
                Some(p) if denied(p, a.home, a.data) => Refuse::Denied,
                Some(_) => Refuse::Gone,
                None => Refuse::NotHandedOver,
            });
        }
    };
    let g = file_item(a.grants, &canon);
    if g.is_none() && !in_opened_folder(a, &canon) { return Err(Refuse::NotHandedOver); }
    if denied(&canon, a.home, a.data) { return Err(Refuse::Denied); }
    if !std::fs::metadata(&canon).map(|m| m.is_file()).unwrap_or(false) { return Err(Refuse::Gone); }
    if g.is_some_and(|g| g.how == How::Screen && !g.ok) && !a.ui { return Err(Refuse::NeedsAPerson); }
    Ok(canon)
}

/// The item for the file at `p`: folders are not read.
fn file_item<'a>(grants: &'a [Grant], p: &Path) -> Option<&'a Grant> {
    grants.iter().find(|g| !g.dir && g.path == p)
}

/// Row 3 widened (spec §19 item 6): a person asks for `p` (resolved) right in a folder of the list that somebody opened,
/// and neither its name nor the folder's is hidden. One level only.
fn in_opened_folder(a: &Ask, p: &Path) -> bool {
    a.ui
        && !hidden(p)
        && p.parent().is_some_and(|up| !hidden(up) && a.grants.iter().any(|g| g.dir && g.ok && g.path == up))
}

/// Whether the name of `p` (resolved, so a link's target counts) starts with `.`: such a folder is never one of the list
/// (`.git`, `.config`), and such a file is not read from an opened folder.
pub(super) fn hidden(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

/// The canonical path of a folder to list, or why not. `a.ui` plays no part: what is in a listed folder is told to whoever
/// asks, as its items' sizes are.
pub fn may_list(a: &Ask) -> Result<PathBuf, Refuse> {
    if !a.alive { return Err(Refuse::NoSession); }
    let folder = |p: &Path| a.grants.iter().any(|g| g.dir && g.path == p);
    let canon = match std::fs::canonicalize(a.path) {
        Ok(c) => c,
        Err(_) => {
            let l = lexical(a.path);
            return Err(if folder(&l) || folder(&nearest(&l)) { Refuse::Gone } else { Refuse::NotHandedOver });
        }
    };
    if !folder(&canon) { return Err(Refuse::NotHandedOver); }
    if denied(&canon, a.home, a.data) || excluded_dir(&canon, a.home) || hidden(&canon) { return Err(Refuse::Denied); }
    if !std::fs::metadata(&canon).map(|m| m.is_dir()).unwrap_or(false) { return Err(Refuse::Gone); }
    Ok(canon)
}

/// Whether `canon` is a folder nobody may open (spec §19 item 1): the root, home, a drive or network share root and a few
/// system places.
/// Home is compared as given and resolved, since `canon` is resolved and home may be a link.
pub fn excluded_dir(canon: &Path, home: &Path) -> bool {
    let (windows, blind) = (cfg!(windows), cfg!(any(target_os = "macos", windows)));
    let path = canon.to_string_lossy();
    let mut homes = vec![home.to_path_buf()];
    homes.extend(std::fs::canonicalize(home).ok().filter(|c| c != home));
    homes.iter().any(|h| excluded_on(&path, &h.to_string_lossy(), windows, blind))
}

/// `excluded_dir` by text: `windows` also splits on `\`, `blind` ignores case.
fn excluded_on(path: &str, home: &str, windows: bool, blind: bool) -> bool {
    let parts = |s: &str| -> Vec<String> {
        let s = match s.strip_prefix(r"\\?\") {
            Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest,
            _ => s,
        };
        s.split(|c| c == '/' || (windows && c == '\\')).filter(|p| !p.is_empty())
            .map(|p| if blind { p.to_lowercase() } else { p.to_string() }).collect()
    };
    let p = parts(path);
    if p == parts(home) { return true; }
    if windows {
        // A network share: its root (`\\server\share`), as a drive's; all below it is anybody's.
        let unc = path.get(..8).filter(|s| s.eq_ignore_ascii_case(r"\\?\UNC\")).map(|_| &path[8..])
            .or_else(|| path.strip_prefix(r"\\").filter(|_| !path.starts_with(r"\\?\")));
        if let Some(rest) = unc { return rest.split(['\\', '/']).filter(|p| !p.is_empty()).count() <= 2; }
    }
    let is = |want: &[&str]| p.len() == want.len() && p.iter().zip(want).all(|(x, w)| same(x, w, blind));
    let starts = |want: &[&str]| p.len() >= want.len() && p.iter().zip(want).all(|(x, w)| same(x, w, blind));
    let first = p.first().map(String::as_str).unwrap_or("");
    if windows && first.len() == 2 && first.ends_with(':') {
        // A drive: its root, the system with all below it, and the folders that hold every program's and user's own.
        return p.len() == 1
            || same(&p[1], "Windows", blind)
            || [["Program Files"], ["Program Files (x86)"], ["Users"]].iter().any(|w| is(&[first, w[0]]));
    }
    // With all below them; `/usr/local` is anybody's.
    let whole: [&[&str]; 9] = [&["System"], &["bin"], &["sbin"], &["etc"], &["private", "etc"], &["dev"], &["proc"], &["sys"], &["usr"]];
    if whole.iter().any(|w| starts(w)) { return !starts(&["usr", "local"]); }
    // Only themselves.
    let own: [&[&str]; 10] = [&[], &["Users"], &["home"], &["Library"], &["Applications"], &["private"], &["private", "var"], &["var"], &["opt"], &["Volumes"]];
    own.iter().any(|w| is(w))
}

/// Text in a path compared, case-blind or not; `a` is already lower case when blind.
fn same(a: &str, b: &str, blind: bool) -> bool {
    if blind { a == b.to_lowercase() } else { a == b }
}

/// Whether `a` is `b` or under it, by path components; case-blind where the file system is.
pub(crate) fn under(a: &Path, b: &Path) -> bool {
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

    fn grant(p: PathBuf, how: How, ok: bool) -> Grant { Grant { path: p, how, by: "t".into(), at: 1, seen: None, ok, dir: false, opened: false } }
    #[cfg(unix)]
    fn folder(p: PathBuf, how: How, ok: bool) -> Grant { Grant { dir: true, ..grant(p, how, ok) } }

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

    #[test]
    fn excluded_table() {
        let home = "/Users/u";
        for p in ["/", "/Users", "/Users/u", "/home", "/Library", "/Applications", "/private", "/private/var", "/var", "/opt", "/Volumes",
            "/System", "/System/Library/Fonts", "/usr", "/usr/bin", "/bin", "/sbin/x", "/etc", "/private/etc/ssh", "/dev", "/proc/1", "/sys/class", "/Users/u/"] {
            assert!(excluded_on(p, home, false, false), "{p}");
        }
        for p in ["/usr/local", "/usr/local/lib", "/tmp/x", "/private/tmp/x", "/Users/u/proj", "/Library/Fonts", "/opt/homebrew", "/Volumes/USB", "/var/log", "/Users/uu"] {
            assert!(!excluded_on(p, home, false, false), "{p}");
        }
        let home = r"C:\Users\u";
        for p in [r"C:\", r"D:\", r"C:\Windows", r"c:\windows\system32", r"C:\Program Files", r"C:\Program Files (x86)", r"C:\Users", r"C:\Users\u", r"c:\users\U", r"\\?\C:\Windows", r"\\?\C:\"] {
            assert!(excluded_on(p, home, true, true), "{p}");
        }
        for p in [r"C:\Program Files\App", r"C:\Users\u\proj", r"D:\work", r"\\?\D:\work"] {
            assert!(!excluded_on(p, home, true, true), "{p}");
        }
        // A network share's root, not what is below it.
        for p in [r"\\?\UNC\server\share", r"\\?\unc\Server\Share\", r"\\server\share", r"\\server\share\", r"\\server"] {
            assert!(excluded_on(p, home, true, true), "{p}");
        }
        for p in [r"\\?\UNC\server\share\proj", r"\\server\share\proj", r"\\server\share\a\b"] {
            assert!(!excluded_on(p, home, true, true), "{p}");
        }
        // Case counts only where the file system ignores it.
        assert!(excluded_on("/SYSTEM/x", "/Users/u", false, true));
        assert!(!excluded_on("/SYSTEM/x", "/Users/u", false, false));
    }

    #[cfg(unix)]
    #[test]
    fn excluded_dir_knows_home_through_a_link() {
        let e = env();
        let link = e.root.join("lhome");
        std::os::unix::fs::symlink(&e.home, &link).unwrap();
        assert!(excluded_dir(&e.home, &link));
        assert!(!excluded_dir(&e.home.join("proj"), &link));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_in_a_tapped_folder() {
        use std::os::unix::fs::symlink;
        let e = env();
        let d = e.root.join("d");
        let b = d.join("b.md");
        fs::write(&b, "b").unwrap();
        fs::create_dir_all(d.join("x")).unwrap();
        fs::write(d.join("x/c.md"), "c").unwrap();
        fs::write(d.join(".env"), "s").unwrap();
        fs::create_dir_all(e.root.join("e")).unwrap();
        fs::write(e.root.join("e/o.md"), "o").unwrap();
        symlink(e.root.join("e/o.md"), d.join("l.md")).unwrap();
        symlink(&b, d.join("m.md")).unwrap();
        symlink(d.join(".env"), d.join("m2.md")).unwrap();
        let tapped = [folder(d.clone(), How::Screen, true)];
        // 1 a person, in the folder they opened
        assert_eq!(run(&e, true, &tapped, &b, true), Ok(b.clone()));
        // 2 a command
        assert_eq!(run(&e, true, &tapped, &b, false), Err(Refuse::NotHandedOver));
        // 3 nobody opened the folder
        assert_eq!(run(&e, true, &[folder(d.clone(), How::Screen, false)], &b, true), Err(Refuse::NotHandedOver));
        // 4 one level only
        assert_eq!(run(&e, true, &tapped, &d.join("x/c.md"), true), Err(Refuse::NotHandedOver));
        // 5 hidden
        assert_eq!(run(&e, true, &tapped, &d.join(".env"), true), Err(Refuse::NotHandedOver));
        // 6 a link out of the folder
        assert_eq!(run(&e, true, &tapped, &d.join("l.md"), true), Err(Refuse::NotHandedOver));
        // 7 a link inside it; the real name counts, so not to a hidden one
        assert_eq!(run(&e, true, &tapped, &d.join("m.md"), true), Ok(b.clone()));
        assert_eq!(run(&e, true, &tapped, &d.join("m2.md"), true), Err(Refuse::NotHandedOver));
        // 8 a handed-over folder somebody opened
        assert_eq!(run(&e, true, &[folder(d.clone(), How::Said, true)], &b, true), Ok(b.clone()));
        assert_eq!(run(&e, true, &[folder(d.clone(), How::Said, false)], &b, true), Err(Refuse::NotHandedOver));
        // 10 a folder in it is no file
        assert_eq!(run(&e, true, &tapped, &d.join("x"), true), Err(Refuse::Gone));
        // 11 a hidden folder, though somebody opened it
        let git = e.root.join(".git");
        fs::create_dir_all(&git).unwrap();
        fs::write(git.join("config"), "c").unwrap();
        assert_eq!(run(&e, true, &[folder(git.clone(), How::Screen, true)], &git.join("config"), true), Err(Refuse::NotHandedOver));
        // 9 gone
        fs::remove_file(&b).unwrap();
        assert_eq!(run(&e, true, &tapped, &b, true), Err(Refuse::Gone));
        assert_eq!(run(&e, true, &tapped, &b, false), Err(Refuse::NotHandedOver));
    }

    #[cfg(unix)]
    #[test]
    fn may_list_table() {
        use std::os::unix::fs::symlink;
        let e = env();
        let d = e.root.join("d");
        fs::create_dir_all(d.join("x")).unwrap();
        fs::create_dir_all(e.root.join("e")).unwrap();
        let list = |alive: bool, grants: &[Grant], path: &Path| may_list(&Ask { alive, grants, path, ui: false, home: &e.home, data: &e.data });
        let untapped = [folder(d.clone(), How::Screen, false)];
        assert_eq!(list(true, &untapped, &d), Ok(d.clone()));
        assert_eq!(list(true, &untapped, &e.root.join("e")), Err(Refuse::NotHandedOver));
        assert_eq!(list(true, &[grant(d.clone(), How::Said, true)], &d), Err(Refuse::NotHandedOver));
        assert_eq!(list(true, &[folder(d.clone(), How::Screen, true)], &d.join("x")), Err(Refuse::NotHandedOver));
        assert_eq!(list(false, &untapped, &d), Err(Refuse::NoSession));
        let local = e.data.join("local");
        assert_eq!(list(true, &[folder(local.clone(), How::Said, true)], &local), Err(Refuse::Denied));
        assert_eq!(list(true, &[folder(e.home.clone(), How::Said, true)], &e.home), Err(Refuse::Denied));
        let link = e.root.join("l");
        symlink(&d, &link).unwrap();
        assert_eq!(list(true, &untapped, &link), Ok(d.clone()));
        // A hidden folder, also through a link with a plain name; a link with a hidden name to a plain folder is the folder.
        let git = e.root.join(".git");
        fs::create_dir_all(&git).unwrap();
        symlink(&git, e.root.join("g")).unwrap();
        symlink(&d, e.root.join(".l")).unwrap();
        let hid = [folder(git.clone(), How::Screen, true)];
        assert_eq!(list(true, &hid, &git), Err(Refuse::Denied));
        assert_eq!(list(true, &hid, &e.root.join("g")), Err(Refuse::Denied));
        assert_eq!(list(true, &untapped, &e.root.join(".l")), Ok(d.clone()));
        fs::remove_dir_all(&d).unwrap();
        assert_eq!(list(true, &untapped, &d), Err(Refuse::Gone));
        assert_eq!(list(true, &untapped, &d.join("..").join("d")), Err(Refuse::Gone));
        assert_eq!(list(true, &[], &d), Err(Refuse::NotHandedOver));
        fs::write(&d, "now a file").unwrap();
        assert_eq!(list(true, &untapped, &d), Err(Refuse::Gone));
    }
}
