//! `rapp ctx init|here|ls`: where a project's context lives. The entries are in CONTEXT.md in a git repo;
//! rapp only records which repo and which local directory.

use crate::ctx_store::repo_root;
use crate::ctx_table::{has_password, template};
use crate::out::Out;
use serde_json::json;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum What {
    Init { with: Vec<String> },
    Here { project: String, dir: Option<String>, repo: Option<String>, replace: bool },
    Ls { project: Option<String>, all: bool },
}

/// A word safe to show in a usage error: an address with a password is not echoed.
fn shown(w: &str) -> String {
    if has_password(w) { "（带口令的地址）".into() } else { w.to_string() }
}

/// The value after an option; one that looks like another option is a missing value.
fn value<'a>(it: &mut std::slice::Iter<'a, String>, opt: &str) -> Result<&'a String, String> {
    match it.next() {
        Some(v) if !v.starts_with("--") => Ok(v),
        _ => Err(format!("{opt} 后面要写值")),
    }
}

/// `--with` names: split on ',' and '，', trimmed, empty pieces dropped.
fn names(v: &str) -> Result<Vec<String>, String> {
    let list: Vec<String> =
        v.split([',', '，']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
    if list.is_empty() { Err("--with 后面要写名字".into()) } else { Ok(list) }
}

/// `ctx init|here|ls …`; the bool is `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (sub, rest) = args.split_first().ok_or("要写 init、here 或 ls")?;
    let mut json = false;
    let mut words: Vec<&String> = vec![];
    let (mut with, mut repo, mut replace, mut all) = (None, None, false, false);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match (sub.as_str(), a.as_str()) {
            (_, "--json") => json = true,
            ("init", "--with") => with = Some(names(value(&mut it, "--with")?)?),
            ("here", "--repo") => repo = Some(value(&mut it, "--repo")?.clone()),
            ("here", "--replace") => replace = true,
            ("ls", "--all") => all = true,
            (_, o) if o.starts_with("--") => return Err(format!("不认识的选项：{}", shown(o))),
            _ => words.push(a),
        }
    }
    let extra = |from: usize| match words.get(from) {
        Some(w) => Err(format!("多写了：{}", shown(w))),
        None => Ok(()),
    };
    let what = match sub.as_str() {
        "init" => {
            extra(0)?;
            What::Init { with: with.unwrap_or_default() }
        }
        "here" => {
            let project = words.first().ok_or("要写项目")?.to_string();
            extra(2)?;
            What::Here { project, dir: words.get(1).map(|d| d.to_string()), repo, replace }
        }
        "ls" => {
            extra(1)?;
            if all && !words.is_empty() {
                return Err("写了项目就不能再用 --all".into());
            }
            What::Ls { project: words.first().map(|p| p.to_string()), all }
        }
        other => return Err(format!("不认识的命令：ctx {}", shown(other))),
    };
    Ok((what, json))
}

#[derive(Debug, PartialEq)]
pub enum InitErr {
    NotARepo,
    Exists(PathBuf),
    UnknownPreset(String),
    Io(String),
}

/// All of `init`, without the process or the terminal: Ok is the file written. Never overwrites.
pub fn init_at(cwd: &Path, with: &[String]) -> Result<PathBuf, InitErr> {
    let root = repo_root(cwd).ok_or(InitErr::NotARepo)?;
    let text = template(with).map_err(InitErr::UnknownPreset)?;
    let file = root.join("CONTEXT.md");
    // create_new does not follow a symlink, so a dangling one counts as existing too.
    let mut f = OpenOptions::new().write(true).create_new(true).open(&file).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists { InitErr::Exists(file.clone()) } else { InitErr::Io(e.to_string()) }
    })?;
    if let Err(e) = f.write_all(text.as_bytes()).and_then(|_| f.flush()) {
        drop(f);
        let _ = std::fs::remove_file(&file);
        return Err(InitErr::Io(e.to_string()));
    }
    Ok(file)
}

/// The error code and the line `init` prints for a failure; an address with a password is never echoed.
pub fn init_message(e: &InitErr) -> (&'static str, String) {
    match e {
        InitErr::NotARepo => ("failed", "要在 git 仓库里运行".into()),
        InitErr::Exists(f) => ("failed", format!("已经有了：{}", f.display())),
        InitErr::UnknownPreset(w) => {
            let all: Vec<&str> = crate::ctx_table::PRESETS.iter().map(|p| p.0).collect();
            ("usage", format!("没有叫 {} 的预设。可用：{}", crate::say::plain(&shown(w)), all.join("、")))
        }
        InitErr::Io(e) => ("failed", format!("没写成：{}", crate::say::plain(e))),
    }
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    match what {
        What::Init { with } => {
            let cwd = std::env::current_dir().unwrap_or_else(|e| out.fail("failed", &format!("看不到当前目录：{e}"), None));
            match init_at(&cwd, &with) {
                Ok(f) => out.ok(
                    json!({"file": f.display().to_string()}),
                    &format!("已写好 {}\n下一步：rapp ctx here <项目>", f.display()),
                ),
                Err(e) => {
                    let (code, line) = init_message(&e);
                    out.fail(code, &line, None)
                }
            }
        }
        What::Here { .. } | What::Ls { .. } => out.fail("failed", "还没做", None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses_the_three() {
        assert_eq!(parse(&s(&["init"])), Ok((What::Init { with: vec![] }, false)));
        assert_eq!(parse(&s(&["init", "--with", "ones,plain"])), Ok((What::Init { with: s(&["ones", "plain"]) }, false)));
        assert_eq!(parse(&s(&["here", "hemory"])), Ok((What::Here { project: "hemory".into(), dir: None, repo: None, replace: false }, false)));
        assert_eq!(
            parse(&s(&["here", "hemory", "/x", "--repo", "git@h:a/b.git", "--replace"])),
            Ok((What::Here { project: "hemory".into(), dir: Some("/x".into()), repo: Some("git@h:a/b.git".into()), replace: true }, false))
        );
        assert_eq!(parse(&s(&["ls"])), Ok((What::Ls { project: None, all: false }, false)));
        assert_eq!(parse(&s(&["ls", "hemory", "--json"])), Ok((What::Ls { project: Some("hemory".into()), all: false }, true)));
        assert_eq!(parse(&s(&["ls", "--all"])), Ok((What::Ls { project: None, all: true }, false)));
    }

    #[test]
    fn refuses_bad_usage() {
        assert!(parse(&[]).is_err());
        assert!(parse(&s(&["here"])).is_err());
        assert!(parse(&s(&["ls", "a", "--all"])).is_err());
        assert!(parse(&s(&["ls", "--nope"])).is_err());
        assert!(parse(&s(&["init", "--with"])).is_err());
        assert!(parse(&s(&["push"])).is_err());
    }

    #[test]
    fn option_values_and_words_are_checked() {
        assert!(parse(&s(&["init", "--with", "--json"])).is_err());
        assert!(parse(&s(&["here", "p", "--repo", "--replace"])).is_err());
        assert!(parse(&s(&["init", "--with", " , ，"])).is_err());
        assert_eq!(parse(&s(&["init", "--with", "ones， plain,"])), Ok((What::Init { with: s(&["ones", "plain"]) }, false)));
        let e = parse(&s(&["ls", "a", "https://u:secret@h/x"])).unwrap_err();
        assert!(!e.contains("secret"), "{e}");
        let e = parse(&s(&["init", "https://u:secret@h/x"])).unwrap_err();
        assert!(!e.contains("secret"), "{e}");
    }

    #[test]
    fn init_writes_once_at_the_root() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(init_at(t.path(), &[]), Err(InitErr::NotARepo));
        fs::create_dir_all(t.path().join(".git")).unwrap();
        fs::create_dir_all(t.path().join("a/b")).unwrap();
        let f = init_at(&t.path().join("a/b"), &s(&["plain"])).unwrap();
        assert_eq!(f, t.path().join("CONTEXT.md"));
        let before = fs::read_to_string(&f).unwrap();
        assert!(crate::ctx_table::parse(&before).unwrap().entries.len() == 1);
        assert_eq!(init_at(t.path(), &[]), Err(InitErr::Exists(f.clone())));
        assert_eq!(fs::read_to_string(&f).unwrap(), before);
        assert_eq!(init_at(t.path(), &s(&["nope"])), Err(InitErr::UnknownPreset("nope".into())));
    }

    #[test]
    fn init_errors_do_not_echo_a_password() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join(".git")).unwrap();
        let e = init_at(t.path(), &s(&["https://u:secret@h/x"])).unwrap_err();
        let (code, line) = init_message(&e);
        assert_eq!(code, "usage");
        assert!(!line.contains("secret"), "{line}");
        let (code, line) = init_message(&InitErr::UnknownPreset("nope".into()));
        assert_eq!(code, "usage");
        assert!(line.contains("nope") && line.contains("linear"), "{line}");
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_symlink_counts_as_existing() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join(".git")).unwrap();
        let f = t.path().join("CONTEXT.md");
        std::os::unix::fs::symlink(t.path().join("nowhere"), &f).unwrap();
        assert_eq!(init_at(t.path(), &[]), Err(InitErr::Exists(f)));
        assert!(!t.path().join("nowhere").exists());
    }
}
