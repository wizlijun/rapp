//! `local/approve.json` (approve-tier spec §3.5): what a person let an AI tool's permission questions through for, from
//! then on, beyond once: in one session of a terminal, or in a project. Only on this device, never synced. Only a person
//! adds a rule (a reply of the app or the phone); anybody of this device may take one away. What is always asked is kept
//! out where it is decided (`rapp_term::gate::tier`): the file is only ever a list.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const NAME: &str = "approve.json";
/// The lock file's name, beside the file.
pub const LOCK_NAME: &str = "approve.json.lock";
/// The version written.
pub const VERSION: u64 = 1;

/// How far a rule reaches.
pub mod scope {
    /// One run of an AI tool in one terminal: gone when the tool is.
    pub const SESSION: &str = "session";
    /// Every terminal working in one project's directory, until a person takes it away.
    pub const PROJECT: &str = "project";
}

/// One kind let through.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// The same for the same scope, place and kind: adding it again replaces it.
    pub id: String,
    /// [`scope::SESSION`] or [`scope::PROJECT`].
    pub scope: String,
    /// A kind of the gate (`cargo test`, `read-file`, `write-in-dir`).
    pub kind: String,
    /// The project's directory, absolute; for a session rule, the one it was given in.
    pub project: String,
    /// A session rule's terminal (`term:pty:<key>`), its name then, its holder's pid and the AI tool (`ps.app`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// When, in Unix seconds.
    pub since: u64,
    /// The device the person was at.
    #[serde(default)]
    pub device: String,
    /// The question it was given on, in its own words: what the page shows as the example.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Rule {
    /// A rule for `kind` in the session of the AI tool `app` that the holder `holder` of `term` runs.
    #[allow(clippy::too_many_arguments)]
    pub fn session(term: &str, term_name: &str, holder: u32, app: &str, project: &str, kind: &str, since: u64, device: &str, text: Option<String>) -> Rule {
        Rule {
            id: format!("s:{term}:{holder}:{app}:{kind}"),
            scope: scope::SESSION.into(),
            kind: kind.into(),
            project: project.into(),
            term: Some(term.into()),
            term_name: Some(term_name.into()).filter(|n: &String| !n.is_empty()),
            holder: Some(holder),
            app: Some(app.into()),
            since,
            device: device.into(),
            text,
        }
    }

    /// A rule for `kind` in the project whose directory is `project`.
    pub fn project(project: &str, kind: &str, since: u64, device: &str, text: Option<String>) -> Rule {
        Rule { id: format!("p:{project}:{kind}"), scope: scope::PROJECT.into(), kind: kind.into(), project: project.into(), since, device: device.into(), text, ..Default::default() }
    }

    pub fn is_session(&self) -> bool {
        self.scope == scope::SESSION
    }

    pub fn is_project(&self) -> bool {
        self.scope == scope::PROJECT
    }
}

#[derive(Deserialize)]
struct Doc {
    #[serde(default)]
    rules: Vec<Rule>,
}

/// Where it is under the data root.
pub fn path(root: &Path) -> PathBuf {
    crate::config::local(root).join(NAME)
}

/// The rules, and why there are none when the file cannot be used (in words that repeat nothing of it). No file is no
/// rule, and no error. A rule of a scope not known here is left out.
pub fn load(root: &Path) -> (Vec<Rule>, Option<String>) {
    let text = match std::fs::read_to_string(path(root)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), None),
        Err(_) => return (Vec::new(), Some("审批放行的记录读不了，当作什么都没放".into())),
    };
    let doc = serde_json::from_str::<serde_json::Value>(&text).ok().filter(|v| v.is_object());
    match doc.map(serde_json::from_value::<Doc>) {
        Some(Ok(doc)) => (doc.rules.into_iter().filter(|r| r.is_session() || r.is_project()).collect(), None),
        _ => (Vec::new(), Some("审批放行的记录格式不对，当作什么都没放".into())),
    }
}

/// Adds `rules`, each in place of one with its id. A file that cannot be used is replaced: the person added them on
/// purpose. How many were not there before.
pub fn add(root: &Path, rules: Vec<Rule>) -> Result<usize> {
    let _one = Lock::take(root)?;
    let (mut all, _) = load(root);
    let mut new = 0;
    for r in rules {
        match all.iter_mut().find(|a| a.id == r.id) {
            Some(a) => *a = r,
            None => {
                all.push(r);
                new += 1;
            }
        }
    }
    save(root, &all)?;
    Ok(new)
}

/// Takes away the rules `gone` says; nothing is written when there are none. Those taken away.
pub fn remove(root: &Path, gone: impl Fn(&Rule) -> bool) -> Result<Vec<Rule>> {
    let _one = Lock::take(root)?;
    let (all, why) = load(root);
    if why.is_some() {
        return Ok(Vec::new());
    }
    let (out, keep): (Vec<Rule>, Vec<Rule>) = all.into_iter().partition(|r| gone(r));
    if !out.is_empty() {
        save(root, &keep)?;
    }
    Ok(out)
}

/// Written only under [`Lock`], through a temp file of this process's own: rapp-service and rapp-term both write it.
fn save(root: &Path, rules: &[Rule]) -> Result<()> {
    let text = serde_json::to_vec_pretty(&json!({"version": VERSION, "rules": rules}))?;
    let file = path(root);
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let done = crate::config::write_private_via(&file, &tmp, &text);
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Held for the whole of a read, change and write of the file (as `trust.json`'s): let go when dropped.
struct Lock(#[allow(dead_code)] std::fs::File);

impl Lock {
    fn take(root: &Path) -> Result<Lock> {
        let dir = crate::config::local(root);
        std::fs::create_dir_all(&dir)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let f = opts.open(dir.join(LOCK_NAME))?;
        f.lock()?;
        Ok(Lock(f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(kind: &str) -> Rule {
        Rule::project("/w/a", kind, 7, "250068177", Some(format!("approve Bash: {kind}")))
    }

    fn s(kind: &str, holder: u32) -> Rule {
        Rule::session("term:pty:k1", "工作", holder, "claude-code", "/w/a", kind, 8, "250068177", None)
    }

    #[test]
    fn rules_round_trip() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), (vec![], None), "no file: no rule, and no error");
        assert_eq!(add(d.path(), vec![p("cargo test"), s("write-in-dir", 42)]).unwrap(), 2);
        assert_eq!(add(d.path(), vec![Rule { since: 9, ..p("cargo test") }]).unwrap(), 0, "the same id is replaced");
        let (rules, why) = load(d.path());
        assert_eq!(why, None);
        assert_eq!(rules, vec![Rule { since: 9, ..p("cargo test") }, s("write-in-dir", 42)]);
        assert_eq!(rules[0].id, "p:/w/a:cargo test");
        assert_eq!(rules[1].id, "s:term:pty:k1:42:claude-code:write-in-dir");
        assert!(rules[0].is_project() && rules[1].is_session());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(path(d.path())).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_file_that_cannot_be_used_is_no_rule() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(crate::config::local(d.path())).unwrap();
        for bad in ["[]", "{\"rules\": 3}", "not json"] {
            std::fs::write(path(d.path()), bad).unwrap();
            let (rules, why) = load(d.path());
            assert!(rules.is_empty() && why.is_some(), "{bad}");
            assert!(!why.unwrap().contains(bad), "repeats nothing of the file");
            assert!(remove(d.path(), |_| true).unwrap().is_empty(), "nothing to take away");
        }
        std::fs::write(path(d.path()), r#"{"rules":[{"id":"x","scope":"forever","kind":"rm","project":"/","since":1}]}"#).unwrap();
        assert_eq!(load(d.path()), (vec![], None), "a scope not known is left out");
        assert_eq!(add(d.path(), vec![p("ls")]).unwrap(), 1);
        assert_eq!(load(d.path()).0, vec![p("ls")]);
    }

    #[test]
    fn remove_takes_only_what_it_says() {
        let d = tempfile::tempdir().unwrap();
        add(d.path(), vec![p("cargo test"), s("ls", 1), s("ls", 2)]).unwrap();
        let gone = remove(d.path(), |r| r.holder == Some(1)).unwrap();
        assert_eq!(gone, vec![s("ls", 1)]);
        assert_eq!(load(d.path()).0, vec![p("cargo test"), s("ls", 2)]);
        let before = std::fs::metadata(path(d.path())).unwrap().modified().unwrap();
        assert!(remove(d.path(), |r| r.kind == "nope").unwrap().is_empty());
        assert_eq!(std::fs::metadata(path(d.path())).unwrap().modified().unwrap(), before, "nothing written");
    }

    /// rapp-term's grants and rapp-service's page at once never lose each other's rules.
    #[test]
    fn writers_at_once_lose_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_path_buf();
        let n = 40;
        let threads: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|w| {
                let root = root.clone();
                std::thread::spawn(move || {
                    for i in 0..n {
                        add(&root, vec![p(&format!("{w}{i}"))]).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let (rules, why) = load(&root);
        assert_eq!((rules.len(), why), (2 * n, None));
    }
}
