//! Which document it is on any computer (step 3 spec §11.2), and the switch to another one as the main one (§11.4, §11.5):
//! the same document is the same path in the same vault (its `.notemd/vault-id`) or the same Git repository (the `origin`
//! in its `.git/config`, read as a file: no Git is run). The roots found are kept in `docs/homes.json`; the documents that
//! are kept on another computer now in `docs/moved.json`.

use super::open::Open;
use super::watch::{Shared, MAX_BYTES};
use super::write::hold;
use super::{place, Docs};
use crate::res::local::{fit, now_ms, user_home};
use rapp_net::line::{err, ok};
use rapp_net::msg::{DocFrom, DocHome, DocTo};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The answer of a computer that has no such document.
pub const NOT_HERE: &str = "not here";
/// The answer to a write of a document that is kept on another computer now.
pub const MOVED: &str = "moved";
/// The most roots `homes.json` keeps.
const ROOTS: usize = 256;
/// The most documents told to be kept on another computer.
const MOST_MOVED: usize = 1024;

/// A vault or a repository, and where it is here.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(super) struct Root {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<String>,
    pub root: PathBuf,
}

#[derive(Serialize, Deserialize, Default)]
struct Roots {
    version: u32,
    roots: Vec<Root>,
}

#[derive(Serialize, Deserialize, Default)]
struct Moved {
    version: u32,
    /// By the path here, links followed.
    docs: BTreeMap<String, DocTo>,
}

/// Which document `real` is on any computer, and the root of its vault or repository; None: it is in neither.
pub(super) fn home_of(real: &Path) -> Option<(DocHome, PathBuf)> {
    let rel = |root: &Path| -> Option<String> {
        let parts: Vec<String> = real.strip_prefix(root).ok()?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        (!parts.is_empty()).then(|| parts.join("/"))
    };
    let dirs = || real.ancestors().skip(1);
    if let Some((root, id)) = dirs().find_map(|d| vault_id(d).map(|id| (d.to_path_buf(), id))) {
        return Some((DocHome { vault: Some(id), git: None, rel: rel(&root)? }, root));
    }
    let (root, git) = dirs().find_map(|d| git_dir(d).map(|g| (d.to_path_buf(), g)))?;
    let origin = origin_of(&std::fs::read_to_string(git.join("config")).ok()?)?;
    Some((DocHome { vault: None, git: Some(origin), rel: rel(&root)? }, root))
}

/// The id of the vault whose root `dir` is.
fn vault_id(dir: &Path) -> Option<String> {
    let id = std::fs::read_to_string(dir.join(".notemd").join("vault-id")).ok()?;
    let id = id.trim();
    (!id.is_empty() && id.len() <= 200).then(|| id.to_string())
}

/// Where the Git folder with the `config` is of the repository whose working tree is `dir`: `.git`, or for a worktree what
/// its `.git` file says and the folder that one shares.
fn git_dir(dir: &Path) -> Option<PathBuf> {
    let dot = dir.join(".git");
    let m = std::fs::metadata(&dot).ok()?;
    if m.is_dir() {
        return Some(dot);
    }
    let said = std::fs::read_to_string(&dot).ok()?;
    let to = said.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let git = if Path::new(to).is_absolute() { PathBuf::from(to) } else { dir.join(to) };
    let common = std::fs::read_to_string(git.join("commondir")).ok().map(|c| c.trim().to_string());
    let common = common.filter(|c| !c.is_empty()).map(|c| if Path::new(&c).is_absolute() { PathBuf::from(c) } else { git.join(c) });
    Some(common.unwrap_or(git))
}

/// The `origin` of a `.git/config`, as every computer writes it: [normal].
pub(super) fn origin_of(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            let name = line.trim_start_matches('[').trim_end_matches(']').trim();
            in_origin = name.strip_prefix("remote").map(str::trim).is_some_and(|n| n.trim_matches('"') == "origin");
            continue;
        }
        if !in_origin {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim().eq_ignore_ascii_case("url") {
                return normal(v.trim().trim_matches('"'));
            }
        }
    }
    None
}

/// `https://user@github.com:443/X/Y.git`, `git@github.com:X/Y.git`, `ssh://git@github.com/X/Y`: all `github.com/x/y`.
pub(super) fn normal(url: &str) -> Option<String> {
    let url = url.trim();
    let (rest, scheme) = match url.split_once("://") {
        Some((_, rest)) => (rest, true),
        None => (url, false),
    };
    let (host, path) = if scheme {
        rest.split_once('/').unwrap_or((rest, ""))
    } else {
        match rest.split_once(':') {
            // `git@host:path`, not a path of Windows.
            Some((h, p)) if !h.contains('/') && h.len() > 1 => (h, p),
            _ => ("", rest),
        }
    };
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = match host.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => host,
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    let out = if host.is_empty() { path.to_string() } else { format!("{host}/{path}") };
    let out = out.to_lowercase();
    (!out.trim_matches('/').is_empty()).then_some(out)
}

/// Whether `rel` is a path inside a root: no way out of it, nothing absolute.
fn good_rel(rel: &str) -> bool {
    !rel.is_empty() && !rel.starts_with('/') && !rel.contains('\\') && !rel.contains(':') && rel.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

impl Shared {
    fn roots_file(&self) -> PathBuf {
        self.store.dir().join("homes.json")
    }

    fn moved_file(&self) -> PathBuf {
        self.store.dir().join("moved.json")
    }

    /// The roots found before.
    fn roots(&self) -> Vec<Root> {
        std::fs::read(self.roots_file()).ok().and_then(|b| serde_json::from_slice::<Roots>(&b).ok()).map(|r| r.roots).unwrap_or_default()
    }

    /// Keeps `root` in `homes.json`, if it is not there yet.
    fn remember(&self, root: Root) {
        let mut all = self.roots();
        if all.contains(&root) {
            return;
        }
        all.retain(|r| r.root != root.root);
        all.insert(0, root);
        all.truncate(ROOTS);
        let _ = self.store.save(&self.roots_file(), &serde_json::to_vec(&Roots { version: 1, roots: all }).unwrap_or_default(), false);
    }

    /// `home` of the document at `real`, for `more`: null when it has none.
    pub(super) fn home_json(&self, real: &Path) -> Value {
        match home_of(real) {
            Some((home, root)) => {
                self.remember(Root { vault: home.vault.clone(), git: home.git.clone(), root });
                json!(home)
            }
            None => Value::Null,
        }
    }

    /// Where the document at `real` is kept now, if that is another computer.
    pub(super) fn moved_to(&self, real: &Path) -> Option<DocTo> {
        let all = std::fs::read(self.moved_file()).ok().and_then(|b| serde_json::from_slice::<Moved>(&b).ok())?;
        all.docs.get(&*real.to_string_lossy()).cloned()
    }

    /// `moved` for `more`: `{"device","name","at"}`, or null.
    pub(super) fn moved_json(&self, real: &Path) -> Value {
        self.moved_to(real).map_or(Value::Null, |t| json!({"device": t.device, "name": t.name, "at": t.at}))
    }

    /// The refusal of a write of the document at `real` when it is kept on another computer now.
    pub(super) fn moved_refusal(&self, real: &Path) -> Option<Value> {
        self.moved_to(real).map(|to| json!({"ok": false, "error": MOVED, "to": to}))
    }

    fn set_moved(&self, real: &Path, to: Option<DocTo>) -> std::io::Result<()> {
        // Not while it is asked for or written: what is written then is in before, and answered so (step 3 spec §11.5).
        let asked = self.writing.asked(real);
        let _asked = hold(&asked);
        let doc = self.writing.lock(real);
        let _doc = hold(&doc);
        let lock = self.writing.lock(&self.moved_file());
        let _mine = hold(&lock);
        let mut all = std::fs::read(self.moved_file()).ok().and_then(|b| serde_json::from_slice::<Moved>(&b).ok()).unwrap_or_default();
        let key = real.to_string_lossy().into_owned();
        if to.is_some() && all.docs.len() >= MOST_MOVED && !all.docs.contains_key(&key) {
            return Err(std::io::ErrorKind::StorageFull.into());
        }
        let changed = match to {
            Some(to) => all.docs.insert(key, to.clone()) != Some(to),
            None => all.docs.remove(&key).is_some(),
        };
        if changed {
            all.version = 1;
            self.store.save(&self.moved_file(), &serde_json::to_vec(&all)?, false)?;
            self.tell_more();
        }
        Ok(())
    }
}

impl Docs {
    /// `doc_find` (step 3 spec §11.2): where this computer has the document that is `home`, looking in the roots it knows
    /// and from the folders it knows of (`near`: the documents watched and kept open, what terminals handed over, where
    /// they work), up to a root of that vault or repository. Blocks.
    pub(super) fn find(&self, home: &DocHome, near: Vec<PathBuf>) -> Value {
        let s = &self.shared;
        if !good_rel(&home.rel) || home.vault.is_none() == home.git.is_none() {
            return err("bad_args");
        }
        let (Ok(user), data) = (user_home(), s.data()) else { return err(NOT_HERE) };
        let same = |d: &Path| match (&home.vault, &home.git) {
            (Some(v), _) => vault_id(d).as_deref() == Some(v.as_str()),
            (_, Some(g)) => git_dir(d).and_then(|g| std::fs::read_to_string(g.join("config")).ok()).and_then(|c| origin_of(&c)).as_deref() == Some(g.as_str()),
            _ => false,
        };
        let known = s.roots().into_iter().filter(|r| r.vault == home.vault && r.git == home.git).map(|r| r.root);
        let from: Vec<PathBuf> = s.opened().into_iter().map(|o| o.path).chain(s.watched()).chain(near).collect();
        let mut tried = std::collections::HashSet::new();
        let found = from.iter().flat_map(|p| p.ancestors().map(Path::to_path_buf).collect::<Vec<_>>());
        for root in known.chain(found) {
            if !tried.insert(root.clone()) || !same(&root) {
                continue;
            }
            let file = home.rel.split('/').fold(root.clone(), |p, c| p.join(c));
            let Ok((real, size)) = fit(&file, &user, &data) else { continue };
            // What may not be written is not found either (§12.1).
            if size > MAX_BYTES || !real.is_file() || place::may(&real, &user, &data).is_err() {
                continue;
            }
            s.remember(Root { vault: home.vault.clone(), git: home.git.clone(), root });
            let bytes = std::fs::read(&real).unwrap_or_default();
            let last = s.store.rows(&real, now_ms()).pop();
            let mtime = std::fs::metadata(&real).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            let at = last.as_ref().filter(|l| l.rev == rapp_docs::rev(&bytes)).map(|l| l.at).or(mtime.map(|d| d.as_millis() as u64)).unwrap_or(0);
            return ok(json!({"path": real, "rev": rapp_docs::rev(&bytes), "n": last.map_or(0, |l| l.n), "size": size, "at": at}));
        }
        err(NOT_HERE)
    }

    /// A document of this computer that `doc_find` finds, at `asked` (step 3 spec §11.3): in a root it knows of the same vault
    /// or repository (`homes.json`), where documents may be written, not too big. A device that logged in may read it and
    /// its versions before it takes it, as the phone compares it then; nothing of it is kept open for that, nor written.
    /// Blocks.
    pub(super) fn found(&self, asked: &Path) -> Option<PathBuf> {
        let s = &self.shared;
        let (user, data) = (user_home().ok()?, s.data());
        let (real, size) = fit(asked, &user, &data).ok()?;
        let (home, root) = home_of(&real)?;
        let known = s.roots().into_iter().any(|r| r.root == root && r.vault == home.vault && r.git == home.git);
        (known && size <= MAX_BYTES && place::may(&real, &user, &data).is_ok()).then_some(real)
    }

    /// `doc_take` (§11.4): this computer keeps the document at `real` from now on, instead of `from`: kept open, a version of
    /// it now. Not a byte of it is written, and it is not kept on another one any more. Blocks.
    pub(super) fn take(&self, real: &Path, from: &DocFrom) -> Value {
        let s = &self.shared;
        let (user, data) = match user_home() {
            Ok(h) => (h, s.data()),
            Err(why) => return err(why),
        };
        let (real, size) = match fit(real, &user, &data) {
            Ok(f) => f,
            Err(why) => return err(why),
        };
        if size > MAX_BYTES {
            return err("too big");
        }
        // What may not be written here may not be kept here either.
        if let Err(no) = place::may(&real, &user, &data) {
            return json!({"ok": false, "error": "unwritable", "why": no.as_str()});
        }
        // Only what is found so: in a Vault or a repository.
        if home_of(&real).is_none() {
            return err(NOT_HERE);
        }
        let Ok(bytes) = std::fs::read(&real) else { return err("no file") };
        if std::str::from_utf8(&bytes).is_err() || bytes.contains(&0) {
            return err("not text");
        }
        let new = Open { path: real.clone(), at: now_ms(), term: String::new(), title: String::new(), from: Some(from.clone()) };
        if !s.keep_open(new) {
            return err("too many");
        }
        let lock = s.writing.lock(&real);
        let kept = {
            let _mine = hold(&lock);
            s.saw(&real, &bytes, None)
        };
        if s.set_moved(&real, None).is_err() {
            return err("full");
        }
        s.tell_more();
        ok(json!({"path": real, "rev": kept.rev, "n": kept.n}))
    }

    /// `doc_moved` (§11.5): the document at `real` is kept on `to` from now on; None: here again.
    pub(super) fn moved(&self, real: &Path, to: Option<DocTo>) -> Value {
        match self.shared.set_moved(real, to) {
            Ok(()) => ok(json!({})),
            Err(_) => err("full"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::write::tests::ready;
    use super::*;
    use std::fs;

    #[test]
    fn origins_as_every_computer_writes_them() {
        for (url, want) in [
            ("https://github.com/X/Y.git", "github.com/x/y"),
            ("https://user:pw@github.com/X/Y/", "github.com/x/y"),
            ("git@github.com:X/Y.git", "github.com/x/y"),
            ("ssh://git@github.com:22/X/Y", "github.com/x/y"),
            ("ssh://git@gitlab.example.com:2222/group/sub/repo.git", "gitlab.example.com/group/sub/repo"),
            ("https://gitee.com/a/b", "gitee.com/a/b"),
        ] {
            assert_eq!(normal(url).as_deref(), Some(want), "{url}");
        }
        assert_eq!(normal(""), None);
        let config = "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = https://x.com/up/y\n[remote \"origin\"]\n\turl = git@github.com:Me/Repo.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";
        assert_eq!(origin_of(config).as_deref(), Some("github.com/me/repo"));
        assert_eq!(origin_of("[core]\n"), None);
    }

    #[test]
    fn a_vault_a_repository_and_a_worktree() {
        let d = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(d.path()).unwrap();
        let vault = root.join("vault");
        fs::create_dir_all(vault.join(".notemd")).unwrap();
        fs::write(vault.join(".notemd/vault-id"), "v-1\n").unwrap();
        fs::create_dir_all(vault.join("project/rapp")).unwrap();
        let a = vault.join("project/rapp/a.md");
        fs::write(&a, "x").unwrap();
        let (home, at) = home_of(&a).unwrap();
        assert_eq!((home, at), (DocHome { vault: Some("v-1".into()), git: None, rel: "project/rapp/a.md".into() }, vault.clone()));
        let repo = root.join("repo");
        fs::create_dir_all(repo.join(".git/worktrees/wt")).unwrap();
        fs::create_dir_all(repo.join("docs")).unwrap();
        fs::write(repo.join(".git/config"), "[remote \"origin\"]\n\turl = https://github.com/X/Y.git\n").unwrap();
        let b = repo.join("docs/b.md");
        fs::write(&b, "x").unwrap();
        assert_eq!(home_of(&b).unwrap().0, DocHome { vault: None, git: Some("github.com/x/y".into()), rel: "docs/b.md".into() });
        // A worktree: its `.git` is a file.
        let wt = root.join("wt");
        fs::create_dir_all(wt.join("docs")).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", repo.join(".git/worktrees/wt").display())).unwrap();
        fs::write(repo.join(".git/worktrees/wt/commondir"), "../..\n").unwrap();
        let c = wt.join("docs/c.md");
        fs::write(&c, "x").unwrap();
        assert_eq!(home_of(&c).unwrap(), (DocHome { vault: None, git: Some("github.com/x/y".into()), rel: "docs/c.md".into() }, wt));
        let alone = root.join("alone.md");
        fs::write(&alone, "x").unwrap();
        assert_eq!(home_of(&alone), None);
        assert!(!good_rel("../x") && !good_rel("/x") && !good_rel("a//b") && !good_rel("C:/x") && good_rel("a/b.md"));
    }

    fn docs() -> (Docs, tempfile::TempDir) {
        let home = tempfile::tempdir().unwrap();
        let docs = Docs::new(&home.path().join("local"));
        ready(&docs);
        (docs, home)
    }

    fn vault(id: &str) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let v = fs::canonicalize(d.path()).unwrap();
        fs::create_dir_all(v.join(".notemd")).unwrap();
        fs::write(v.join(".notemd/vault-id"), id).unwrap();
        fs::create_dir_all(v.join("project")).unwrap();
        (d, v)
    }

    #[test]
    fn found_where_it_is_on_this_computer() {
        let (d, _h) = docs();
        let (_v, v) = vault("v-find");
        let a = v.join("project/a.md");
        fs::write(&a, "# A\n").unwrap();
        let home = DocHome { vault: Some("v-find".into()), git: None, rel: "project/a.md".into() };
        assert_eq!(d.find(&home, vec![]), err(NOT_HERE));
        // From a folder some terminal works in.
        let r = d.find(&home, vec![v.join("project")]);
        assert_eq!((&r["path"], &r["rev"], &r["n"], &r["size"]), (&json!(a), &json!(rapp_docs::rev(b"# A\n")), &json!(0), &json!(4)), "{r}");
        // And then from what it knows.
        assert_eq!(d.find(&home, vec![])["path"], json!(a));
        assert_eq!(d.find(&DocHome { rel: "project/b.md".into(), ..home.clone() }, vec![]), err(NOT_HERE));
        assert_eq!(d.find(&DocHome { rel: "../a.md".into(), ..home.clone() }, vec![]), err("bad_args"));
        assert_eq!(d.find(&DocHome { vault: Some("other".into()), ..home.clone() }, vec![v.clone()]), err(NOT_HERE));
        // What may not be written is not found either.
        for bad in ["ssot/b.md", ".notemd/vault-id", ".notemd/c.md", ".env"] {
            let p = v.join(bad);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
            assert_eq!(d.find(&DocHome { rel: bad.into(), ..home.clone() }, vec![v.clone()]), err(NOT_HERE), "{bad}");
        }
    }

    #[test]
    fn taken_writes_nothing_and_not_what_may_not_be_written() {
        let (d, _h) = docs();
        let (_v, v) = vault("v-take");
        let a = v.join("project/a.md");
        fs::write(&a, "# A\n").unwrap();
        let from = DocFrom { device: "111111111".into(), name: "Mac mini".into(), path: "/Users/x/v/project/a.md".into(), rev: "r".into(), n: 7 };
        d.shared.set_moved(&a, Some(DocTo { device: "2".into(), name: "x".into(), path: "/y".into(), at: 1 })).unwrap();
        let r = d.take(&a, &from);
        assert_eq!((&r["ok"], &r["n"], &r["rev"]), (&json!(true), &json!(1), &json!(rapp_docs::rev(b"# A\n"))), "{r}");
        assert_eq!(fs::read(&a).unwrap(), b"# A\n");
        assert!(d.shared.is_open(&a) && d.shared.moved_to(&a).is_none());
        assert_eq!(d.shared.opened()[0].from.as_ref(), Some(&from));
        for bad in ["ssot/b.md", ".notemd/c.md"] {
            let p = v.join(bad);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
            assert_eq!(d.take(&p, &from)["error"], "unwritable", "{bad}");
        }
    }

    /// Only what is in a Vault or a repository can be taken over: it is found that way on another computer (review of the
    /// merge, item 6). A loose file is not registered so.
    #[test]
    fn a_loose_file_is_not_taken() {
        let (d, _h) = docs();
        let loose = tempfile::tempdir().unwrap();
        let a = fs::canonicalize(loose.path()).unwrap().join("a.md");
        fs::write(&a, "# A\n").unwrap();
        let from = DocFrom { device: "111111111".into(), name: "Mac mini".into(), path: "/Users/x/a.md".into(), rev: "r".into(), n: 7 };
        assert_eq!(d.take(&a, &from), err(NOT_HERE));
        assert!(!d.shared.is_open(&a));
    }

    /// Moved away only once what is being asked is done: its answer is kept by then, and asked again it is given (second
    /// review of the merge, item 1).
    #[test]
    fn moved_once_what_is_asked_is_done() {
        let (d, _h) = docs();
        let (_v, v) = vault("v-wait");
        let a = v.join("project/a.md");
        fs::write(&a, "# A
").unwrap();
        let lock = d.shared.writing.asked(&a);
        let asked = hold(&lock);
        let to = DocTo { device: "2".into(), name: "x".into(), path: "/y".into(), at: 1 };
        std::thread::scope(|sc| {
            let moving = sc.spawn(|| d.moved(&a, Some(to)));
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(!moving.is_finished() && d.shared.moved_to(&a).is_none());
            drop(asked);
            assert_eq!(moving.join().unwrap()["ok"], true);
        });
        assert!(d.shared.moved_to(&a).is_some());
    }

    #[test]
    fn moved_away_and_back() {
        let (d, _h) = docs();
        let (_v, v) = vault("v-moved");
        let a = v.join("project/a.md");
        fs::write(&a, "# A\n").unwrap();
        assert_eq!(d.shared.moved_json(&a), Value::Null);
        let to = DocTo { device: "222222222".into(), name: "MacBook Air".into(), path: "/Users/y/a.md".into(), at: 5 };
        assert_eq!(d.moved(&a, Some(to.clone())), ok(json!({})));
        assert_eq!(d.shared.moved_json(&a), json!({"device": "222222222", "name": "MacBook Air", "at": 5}));
        assert_eq!(d.shared.moved_refusal(&a), Some(json!({"ok": false, "error": "moved", "to": to})));
        assert_eq!(d.moved(&a, None), ok(json!({})));
        assert_eq!(d.shared.moved_refusal(&a), None);
        assert_eq!(d.shared.home_json(&a), json!({"vault": "v-moved", "rel": "project/a.md"}));
    }
}
