//! The Host directory from the old Chinese names to the English ones (spec 2026-12-10-rapp-host-english-names-design.md
//! §4.2, §4.3): what the patrol says about old names, and `rapp host rename`.

use crate::config::{rel, Config};
use crate::names::{DOCS, LOG};
use crate::store::{self, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the patrol keeps about the names, in `.rapp-host/`.
pub const STATE: &str = "names.json";
/// Said once per directory while it uses an old name.
pub const REMIND: &str = "Host 目录还在用中文文件名，请东家运行 rapp host rename 换成英文名";
/// Said by the first round after `rapp host rename --yes`.
pub const RENAMED: &str = "Host 目录的文件换成了英文名（见 rapp host rename 的输出），重读 CLAUDE.md 和技能，以后用新名字";

/// An old file next to its new one, said once each time it shows up.
pub fn again(old: &str, new: &str) -> String {
    format!("又出现了 {old}，内容挪进 {new} 后删掉它")
}

/// Directories the command leaves alone.
const SKIP: [&str; 4] = [store::STATE, ".git", "state", "bin"];
const CREW_OLD: &str = "派活";
const LAB_OLD: &str = "实验";
const SENT_OLD: &str = "已发.md";
const SENT: &str = "lab/sent.md";
/// How long the command waits for a round that holds the lock.
const LOCK_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NameState {
    /// The reminder to rename was queued.
    #[serde(default)]
    pub reminded: bool,
    /// `rapp host rename --yes` ran here.
    #[serde(default)]
    pub renamed: bool,
    /// The next round tells the Host of the rename.
    #[serde(default)]
    pub tell: bool,
    /// Old files next to their new ones, said already.
    #[serde(default)]
    pub seen: Vec<String>,
}

/// Whether `name` (a path in the Host's directory, with `/`) is one of the old names of the spec's table.
pub fn is_old(name: &str) -> bool {
    let n = name.replace('\\', "/");
    let n = n.trim_start_matches("./");
    DOCS.iter().any(|(_, o)| *o == n) || n == LOG.1 || n == SENT_OLD || n.starts_with("实验/") || n.starts_with("派活/")
}

/// The old names among the files the patrol uses: `files`, then `watch`, as they are in use.
pub fn old_in_use(dir: &Path, cfg: &Config) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let named = [&cfg.files.decide, &cfg.files.status, &cfg.files.log].into_iter().filter_map(|f| cfg.file_name(dir, f));
    for n in named.chain(cfg.watch_paths(dir)) {
        if is_old(&n) && !v.contains(&n) {
            v.push(n);
        }
    }
    v
}

/// The reasons of a round about the names, and what is kept after it.
pub fn check(dir: &Path, cfg: &Config, st: &NameState) -> (Vec<String>, NameState) {
    let mut why = Vec::new();
    let mut next = NameState { seen: Vec::new(), tell: false, ..st.clone() };
    if st.tell {
        why.push(RENAMED.to_string());
    }
    let in_use = old_in_use(dir, cfg);
    if !in_use.is_empty() && !st.reminded {
        why.push(REMIND.to_string());
        next.reminded = true;
    }
    let there = |n: &str| rel(dir, n).is_ok_and(|p| p.is_file());
    for (new, old) in DOCS.iter().copied().chain([LOG]) {
        if in_use.iter().any(|u| u == old) || !there(old) || !(st.renamed || there(new)) {
            continue;
        }
        if !st.seen.iter().any(|s| s == old) {
            why.push(again(old, new));
        }
        next.seen.push(old.to_string());
    }
    (why, next)
}

/// One file from `from` to `to`, paths in the Host's directory with `/`.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub from: String,
    pub to: String,
}

/// The old names in `file` (where it is now) to be rewritten, `count` of them; `to`: where the file ends up.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub file: String,
    pub to: String,
    pub count: usize,
}

/// What `rapp host rename` does.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub moves: Vec<Move>,
    pub edits: Vec<Edit>,
    /// Chinese names not in the table: kept, moved with their directory.
    pub unknown: Vec<Move>,
    /// Moves whose new name is there already (or taken by another, in any case): with one, nothing is done.
    pub conflicts: Vec<Move>,
    /// Links among the files to move (and `rapp-host.json` when it is one): not moved; with one, nothing is done.
    pub links: Vec<String>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.edits.is_empty() && self.conflicts.is_empty() && self.links.is_empty()
    }

    /// Whether it cannot be done as it is.
    pub fn blocked(&self) -> bool {
        !self.conflicts.is_empty() || !self.links.is_empty()
    }

    pub fn replaced(&self) -> usize {
        self.edits.iter().map(|e| e.count).sum()
    }
}

#[derive(Debug)]
pub enum Applied {
    /// No old name to rename or rewrite.
    Nothing,
    Done { plan: Plan, backup: PathBuf, warnings: Vec<String> },
}

#[derive(Debug)]
pub enum ApplyError {
    Conflicts(Plan),
    Failed(String),
}

/// Old names by what replaces them, the most particular first. Each is a file name with its suffix or a directory with
/// its slash; a bare word is left.
const WORDS: [(&str, &str); 4] = [("实验/巡检日志.md", "log/patrol.md"), ("巡检日志.md", "log/patrol.md"), ("实验/已发.md", SENT), (SENT_OLD, SENT)];
const DIRS: [(&str, &str); 2] = [("派活/", "crew/"), ("实验/", "lab/")];
/// The ends of the crew's files: `<名>-任务单.md`.
const ENDS: [(&str, &str); 2] = [("-任务单.md", "-task.md"), ("-交付总结.md", "-report.md")];
const DAILY_OLD: &str = "日报-";
/// How many files of the directory are looked at for names to leave alone.
const MAX_FILES: usize = 50_000;

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

/// `日报-YYYY-MM-DD.md` at the start of `s`: its length and the date.
fn daily_at(s: &str) -> Option<(usize, &str)> {
    let rest = s.strip_prefix(DAILY_OLD)?;
    let date = rest.get(..10).filter(|d| is_date(d))?;
    rest[10..].starts_with(".md").then_some((DAILY_OLD.len() + 10 + 3, date))
}

/// Whether a file named `name` (the last part of a path) is one the table names.
fn table_name(name: &str) -> bool {
    DOCS.iter().any(|(_, o)| *o == name) || name == "巡检日志.md" || name == SENT_OLD || daily_at(name).is_some_and(|(n, _)| n == name.len())
}

/// The replacement at the start of `s`: how much it takes and what it becomes.
fn replacement(s: &str) -> Option<(usize, String)> {
    for (old, new) in WORDS {
        if s.starts_with(old) {
            return Some((old.len(), new.into()));
        }
    }
    if let Some(r) = s.strip_prefix("实验/").and_then(daily_at) {
        return Some(("实验/".len() + r.0, format!("log/daily-{}.md", r.1)));
    }
    if let Some((n, date)) = daily_at(s) {
        return Some((n, format!("daily-{date}.md")));
    }
    for (new, old) in DOCS {
        if s.starts_with(old) {
            return Some((old.len(), new.into()));
        }
    }
    DIRS.iter().find(|(old, _)| s.starts_with(old)).map(|(old, new)| (old.len(), new.to_string()))
}

/// What the rewriting goes by, besides the table: the paths of the files moved out of subdirectories (to where they
/// go), and the names in the directory that are not in the table (left whole), the longest first.
#[derive(Debug, Default, Clone)]
pub struct Words {
    pub paths: Vec<(String, String)>,
    pub keep: Vec<String>,
}

/// `text` with the old names put in the new ones, and how many. A name of `keep` starting somewhere is left whole:
/// names in the directory not in the table that end like one that is.
pub fn rewrite(text: &str, keep: &[String]) -> (String, usize) {
    rewrite_with(text, &Words { paths: Vec::new(), keep: keep.to_vec() })
}

/// `rewrite` with the paths of the files moved too: `实验/现状.md` becomes `lab/现状.md`, where it goes.
pub fn rewrite_with(text: &str, w: &Words) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let (mut i, mut n) = (0, 0);
    'next: while i < text.len() {
        let rest = &text[i..];
        // Not inside a name written in letters: `x等你定.md` is another file.
        let glued = text[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
        if !glued {
            for (from, to) in &w.paths {
                if rest.starts_with(from.as_str()) {
                    out += to;
                    i += from.len();
                    n += 1;
                    continue 'next;
                }
            }
        }
        for k in &w.keep {
            if !k.is_empty() && rest.starts_with(k.as_str()) {
                out += k;
                i += k.len();
                continue 'next;
            }
        }
        for (old, new) in ENDS {
            if rest.starts_with(old) {
                out += new;
                i += old.len();
                n += 1;
                continue 'next;
            }
        }
        if !glued {
            if let Some((len, new)) = replacement(rest) {
                out += &new;
                i += len;
                n += 1;
                continue;
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        i += c.len_utf8().max(1);
    }
    (out, n)
}

/// What is under `dir`/`sub` (links not followed), as paths from `dir` with `/`.
#[derive(Default)]
struct Tree {
    files: Vec<String>,
    links: Vec<String>,
    /// Directories with nothing in them.
    empty: Vec<String>,
}

fn tree(dir: &Path, sub: &str, skip: &[&str], max: usize) -> Tree {
    fn walk(p: &Path, key: &str, depth: usize, skip: &[&str], max: usize, t: &mut Tree) {
        if t.files.len() >= max {
            return;
        }
        let Ok(meta) = std::fs::symlink_metadata(p) else { return };
        if meta.is_symlink() {
            t.links.push(key.to_string());
        } else if meta.is_dir() {
            if depth > 16 || skip.contains(&key) {
                return;
            }
            let Ok(rd) = std::fs::read_dir(p) else { return };
            let mut any = false;
            for e in rd.flatten() {
                any = true;
                let name = e.file_name().to_string_lossy().into_owned();
                let k = if key.is_empty() { name } else { format!("{key}/{name}") };
                walk(&e.path(), &k, depth + 1, skip, max, t);
            }
            if !any && !key.is_empty() {
                t.empty.push(key.to_string());
            }
        } else {
            t.files.push(key.to_string());
        }
    }
    let mut t = Tree::default();
    let p = if sub.is_empty() { dir.to_path_buf() } else { dir.join(sub) };
    walk(&p, sub, 0, skip, max, &mut t);
    t.files.sort();
    t.links.sort();
    t.empty.sort();
    t
}

fn files_under(dir: &Path, sub: &str) -> Vec<String> {
    tree(dir, sub, &[], usize::MAX).files
}

fn base(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

fn chinese(s: &str) -> bool {
    !s.is_ascii()
}

/// Where a file of `派活/` goes: `crew/`, with the old ends of its name changed.
fn crew_to(from: &str) -> String {
    let rest = &from[CREW_OLD.len() + 1..];
    for (old, new) in ENDS {
        if let Some(stem) = rest.strip_suffix(old) {
            return format!("crew/{stem}{new}");
        }
    }
    format!("crew/{rest}")
}

/// Where a file of `实验/` goes: the log and the dailies to `log/`, the sent records to `lab/sent.md`, the rest to
/// `lab/` as named.
fn lab_to(from: &str) -> String {
    let rest = &from[LAB_OLD.len() + 1..];
    if from == LOG.1 {
        return LOG.0.into();
    }
    if rest == SENT_OLD {
        return SENT.into();
    }
    if let Some((_, date)) = daily_at(rest).filter(|(n, _)| *n == rest.len()) {
        return format!("log/daily-{date}.md");
    }
    format!("lab/{rest}")
}

fn there(dir: &Path, p: &str) -> bool {
    rel(dir, p).is_ok_and(|p| std::fs::symlink_metadata(p).is_ok())
}

/// `there`, or a name in the same directory that differs only in case.
fn there_any_case(dir: &Path, p: &str) -> bool {
    if there(dir, p) {
        return true;
    }
    let Ok(path) = rel(dir, p) else { return false };
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return false };
    let name = name.to_string_lossy().to_lowercase();
    std::fs::read_dir(parent).is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().to_lowercase() == name))
}

fn is_file(dir: &Path, p: &str) -> bool {
    rel(dir, p).is_ok_and(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
}

fn is_link(dir: &Path, p: &str) -> bool {
    rel(dir, p).is_ok_and(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink()))
}

/// Whether the file system at `p` (the nearest directory of it that is there) takes names that differ only in case
/// for one. Asked without writing: a name there with a letter in it is looked up in the other case. Nothing there to
/// ask by: taken as blind, which only stops more.
fn case_blind(p: &Path) -> bool {
    let mut at = Some(p);
    while let Some(d) = at {
        if std::fs::symlink_metadata(d).is_ok_and(|m| m.is_dir()) {
            if let Ok(rd) = std::fs::read_dir(d) {
                let names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                let flip = |n: &str| -> String { n.chars().map(|c| if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect() };
                if let Some(n) = names.iter().find(|n| { let f = flip(n); f != **n && !names.contains(&f) }) {
                    return std::fs::symlink_metadata(d.join(flip(n))).is_ok();
                }
            }
        }
        at = d.parent();
    }
    true
}

/// The plan, and what the rewriting goes by.
fn scan(dir: &Path) -> Result<(Plan, Words), String> {
    scan_with(dir, &case_blind)
}

/// `scan`, with `blind` saying where names differing only in case are one.
fn scan_with(dir: &Path, blind: &dyn Fn(&Path) -> bool) -> Result<(Plan, Words), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("读不了 {}：{e}", dir.display()))?;
    let mut top: Vec<(String, bool)> = rd
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir())))
        .collect();
    top.sort();
    let mut p = Plan::default();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut blind_at: std::collections::HashMap<PathBuf, bool> = std::collections::HashMap::new();
    let mut add = |p: &mut Plan, from: String, to: String| {
        let m = Move { from, to };
        let parent = rel(dir, &m.to).ok().and_then(|t| t.parent().map(Path::to_path_buf)).unwrap_or_else(|| dir.to_path_buf());
        let blind = *blind_at.entry(parent.clone()).or_insert_with(|| blind(&parent));
        let there = if blind { there_any_case(dir, &m.to) } else { there(dir, &m.to) };
        if there || !taken.insert(if blind { m.to.to_lowercase() } else { m.to.clone() }) {
            p.conflicts.push(m);
        } else {
            p.moves.push(m);
        }
    };
    for (new, old) in DOCS {
        if is_link(dir, old) {
            p.links.push(old.into());
        } else if is_file(dir, old) {
            add(&mut p, old.into(), new.into());
        }
    }
    for sub in [CREW_OLD, LAB_OLD] {
        let t = tree(dir, sub, &[], usize::MAX);
        p.links.extend(t.links);
        for f in t.files {
            let to = if sub == CREW_OLD { crew_to(&f) } else { lab_to(&f) };
            add(&mut p, f, to);
        }
    }
    if is_link(dir, SENT_OLD) {
        p.links.push(SENT_OLD.into());
    } else if is_file(dir, SENT_OLD) {
        add(&mut p, SENT_OLD.into(), SENT.into());
    }
    if is_link(dir, crate::config::FILE) {
        p.links.push(crate::config::FILE.into());
    }
    // Chinese names not in the table: of the files moved, of those in crew/ and lab/, and at the top.
    for m in p.moves.iter().chain(&p.conflicts) {
        if chinese(base(&m.to)) {
            p.unknown.push(m.clone());
        }
    }
    for sub in ["crew", "lab"] {
        for f in files_under(dir, sub).into_iter().filter(|f| chinese(base(f))) {
            p.unknown.push(Move { from: f.clone(), to: f });
        }
    }
    let known = |n: &str| DOCS.iter().any(|(_, o)| *o == n) || [CREW_OLD, LAB_OLD, SENT_OLD].contains(&n) || SKIP.contains(&n);
    for (name, _) in &top {
        if chinese(name) && !known(name) {
            p.unknown.push(Move { from: name.clone(), to: name.clone() });
        }
    }
    p.unknown.sort_by(|a, b| a.from.cmp(&b.from));

    // The words: the paths moved out of subdirectories; the Chinese names of the directory not in the table (by the
    // last part of the path), and the paths of those not moved.
    let mut paths: Vec<(String, String)> = p.moves.iter().chain(&p.conflicts).filter(|m| m.from.contains('/')).map(|m| (m.from.clone(), m.to.clone())).collect();
    let moved: BTreeSet<&str> = p.moves.iter().chain(&p.conflicts).map(|m| m.from.as_str()).collect();
    let mut keep: Vec<String> = Vec::new();
    for f in tree(dir, "", &SKIP, MAX_FILES).files.iter().filter(|f| chinese(f)) {
        let b = base(f);
        if chinese(b) && !table_name(b) {
            keep.push(b.to_string());
        }
        if f.contains('/') && !moved.contains(f.as_str()) {
            keep.push(f.clone());
        }
    }
    keep.sort();
    keep.dedup();
    paths.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
    keep.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    let w = Words { paths, keep };

    // The files whose old names are rewritten, where they are now.
    let mut texts: Vec<String> = top.iter().filter(|(n, dir)| !dir && (n.ends_with(".md") || n == crate::config::FILE)).map(|(n, _)| n.clone()).collect();
    if let Ok(rd) = std::fs::read_dir(dir.join(".claude").join("skills")) {
        let mut skills: Vec<String> = rd.flatten().map(|e| format!(".claude/skills/{}/SKILL.md", e.file_name().to_string_lossy())).collect();
        skills.sort();
        texts.extend(skills.into_iter().filter(|s| is_file(dir, s)));
    }
    let moved_to_text = |m: &Move| m.to.ends_with(".md") && (m.to.starts_with("crew/") || m.to.starts_with("lab/"));
    texts.extend(p.moves.iter().filter(|m| m.from.contains('/') && moved_to_text(m)).map(|m| m.from.clone()));
    for sub in ["crew", "lab"] {
        texts.extend(files_under(dir, sub).into_iter().filter(|f| f.ends_with(".md")));
    }
    for f in texts {
        if !is_file(dir, &f) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(rel(dir, &f)?) else { continue };
        let (_, count) = rewrite_file(&f, &text, &w);
        if count > 0 {
            let to = p.moves.iter().find(|m| m.from == f).map_or_else(|| f.clone(), |m| m.to.clone());
            p.edits.push(Edit { file: f, to, count });
        }
    }
    Ok((p, w))
}

/// The directories named bare in `rapp-host.json` (`"watch": ["派活"]`), as JSON strings, and what they become.
const BARE_DIRS: [(&str, &str); 2] = [("\"派活\"", "\"crew\""), ("\"实验\"", "\"lab\"")];

/// `rewrite_with`, and in `rapp-host.json` the old directories named bare too: they are paths there, not words.
fn rewrite_file(file: &str, text: &str, w: &Words) -> (String, usize) {
    let (mut out, mut n) = rewrite_with(text, w);
    if file == crate::config::FILE {
        for (old, new) in BARE_DIRS {
            n += out.matches(old).count();
            out = out.replace(old, new);
        }
    }
    (out, n)
}

/// Where a path the config uses goes: a file moved, a directory renamed (`派活` → `crew`, `实验/规则` → `lab/规则`).
fn renamed(path: &str, plan: &Plan, w: &Words) -> String {
    if let Some(m) = plan.moves.iter().find(|m| m.from == path) {
        return m.to.clone();
    }
    match path.trim_end_matches('/') {
        CREW_OLD => "crew".into(),
        LAB_OLD => "lab".into(),
        p => rewrite_with(p, w).0,
    }
}

/// What `rapp host rename` would do in `dir`; nothing is written.
pub fn plan(dir: &Path) -> Result<Plan, String> {
    scan(dir).map(|(p, _)| p)
}

/// `rapp host rename --yes`: holds the patrol's lock (the one `rapp-host.json`'s edits take too), backs up every file
/// it touches and the state it rewrites in `.rapp-host/rename-backup-<tag>/`, moves without overwriting, rewrites, checks
/// that the files the config names are there, and tells the next round. Any step that fails puts it all back.
pub fn apply(dir: &Path, tag: &str) -> Result<Applied, ApplyError> {
    apply_with(dir, tag, &mut |_| Ok(()))
}

fn copy_to(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(p) = to.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("建不了 {}：{e}", p.display()))?;
    }
    std::fs::copy(from, to).map(|_| ()).map_err(|e| format!("复制不了 {}：{e}", from.display()))
}

/// The directories between `dir` and `p`'s parent that are not there, the deepest first.
fn missing_dirs(dir: &Path, p: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut cur = p.parent();
    while let Some(c) = cur {
        if c == dir || !c.starts_with(dir) || c.exists() {
            break;
        }
        v.push(c.to_path_buf());
        cur = c.parent();
    }
    v
}

/// Removes the directories under and including `p` left empty, but not those in `keep` (empty before).
fn remove_emptied(p: &Path, keep: &[PathBuf]) {
    if keep.iter().any(|k| k == p) {
        return;
    }
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            if std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir()) {
                remove_emptied(&e.path(), keep);
            }
        }
    }
    let _ = std::fs::remove_dir(p);
}

/// The size and the time a file was last changed: what tells that someone wrote it.
fn stamp(p: &Path) -> Option<(u64, std::time::SystemTime)> {
    std::fs::symlink_metadata(p).ok().and_then(|m| Some((m.len(), m.modified().ok()?)))
}

/// That the files the config in `dir` uses include each of `want` and that it is there.
fn config_ok(dir: &Path, want: &[String]) -> Result<(), String> {
    let cfg = Config::load(dir)?;
    let mut used: Vec<String> = [&cfg.files.decide, &cfg.files.status, &cfg.files.log].into_iter().filter_map(|f| cfg.file_name(dir, f)).collect();
    used.extend(cfg.watch_paths(dir));
    let bad: Vec<&String> = want.iter().filter(|w| !used.contains(w) || !there(dir, w)).collect();
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!("改完以后 {} 里用的文件对不上：{}", crate::config::FILE, bad.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("、")))
    }
}

/// The files the config uses that are there, as named now.
fn config_files(dir: &Path) -> Result<Vec<String>, String> {
    let cfg = Config::load(dir)?;
    let mut used: Vec<String> = [&cfg.files.decide, &cfg.files.status, &cfg.files.log].into_iter().filter_map(|f| cfg.file_name(dir, f)).collect();
    used.extend(cfg.watch_paths(dir));
    used.retain(|u| there(dir, u));
    used.dedup();
    Ok(used)
}

/// `apply`; `hook` is called before each step with its number (tests make a step fail, or write meanwhile).
fn apply_with(dir: &Path, tag: &str, hook: &mut dyn FnMut(usize) -> Result<(), String>) -> Result<Applied, ApplyError> {
    let failed = ApplyError::Failed;
    Config::load(dir).map_err(failed)?;
    // What cannot be done is said before anything is written, the lock too.
    let (first, _) = scan(dir).map_err(failed)?;
    if first.blocked() {
        return Err(ApplyError::Conflicts(first));
    }
    if first.moves.is_empty() && first.edits.is_empty() {
        return Ok(Applied::Nothing);
    }
    let s = Store::of(dir);
    let _lock = s.lock_wait(LOCK_WAIT).map_err(failed)?;
    let (plan, words) = scan(dir).map_err(failed)?;
    if plan.blocked() {
        return Err(ApplyError::Conflicts(plan));
    }
    if plan.moves.is_empty() && plan.edits.is_empty() {
        return Ok(Applied::Nothing);
    }
    let path = |p: &str| rel(dir, p).map_err(ApplyError::Failed);
    // The files the config uses, by the names they will have.
    let want: Vec<String> = config_files(dir)
        .map_err(failed)?
        .into_iter()
        .map(|f| renamed(&f, &plan, &words))
        .collect();
    // The new text of each file (with its size and time as read), and rapp-host.json read back, before anything is
    // touched.
    let mut texts = Vec::new();
    for e in &plan.edits {
        let p = path(&e.file)?;
        let was = stamp(&p);
        let old = std::fs::read_to_string(&p).map_err(|er| failed(format!("读不了 {}：{er}", e.file)))?;
        let new = rewrite_file(&e.file, &old, &words).0;
        texts.push(((was, old), new));
    }
    for (e, (_, t)) in plan.edits.iter().zip(&texts) {
        if e.to == crate::config::FILE {
            let v: serde_json::Value = serde_json::from_str(t).map_err(|er| failed(format!("改过的 {} 不是合法的 JSON：{er}；什么也没改", e.to)))?;
            Config::parse(&v).map_err(|er| failed(format!("改过的 {} 不对：{er}；什么也没改", e.to)))?;
        }
    }
    let mut backup = s.root.join(format!("rename-backup-{tag}"));
    for n in 2.. {
        if !backup.exists() {
            break;
        }
        backup = s.root.join(format!("rename-backup-{tag}-{n}"));
    }
    let staging = s.root.join(format!("rename-tmp-{tag}"));
    let mut saved: Vec<String> = plan.moves.iter().map(|m| m.from.clone()).chain(plan.edits.iter().map(|e| e.file.clone())).collect();
    saved.sort();
    saved.dedup();
    let prepare = || -> Result<(), String> {
        for f in &saved {
            copy_to(&rel(dir, f)?, &rel(&backup, f)?)?;
        }
        for st in [crate::round::RULES, crate::round::DECIDE, STATE] {
            if s.has(st) {
                copy_to(&s.root.join(st), &backup.join(store::STATE).join(st))?;
            }
        }
        let _ = std::fs::remove_dir_all(&staging);
        for (i, (_, t)) in texts.iter().enumerate() {
            store::write_atomic(&staging.join(i.to_string()), t.as_bytes())?;
        }
        Ok(())
    };
    if let Err(e) = prepare() {
        let _ = std::fs::remove_dir_all(&backup);
        let _ = std::fs::remove_dir_all(&staging);
        return Err(failed(format!("备份没做成：{e}；什么也没改")));
    }
    let mut made: Vec<PathBuf> = Vec::new();
    for m in &plan.moves {
        for d in missing_dirs(dir, &path(&m.to)?) {
            if !made.contains(&d) {
                made.push(d);
            }
        }
    }
    let empty_before: Vec<PathBuf> = [CREW_OLD, LAB_OLD].iter().flat_map(|sub| tree(dir, sub, &[], usize::MAX).empty).filter_map(|e| rel(dir, &e).ok()).collect();
    // Steps: each move, each file put in place, then the config checked.
    let (mut moved, mut replaced) = (0, Vec::new());
    let mut what = String::new();
    let mut step = 0;
    let mut run = || -> Result<(), String> {
        for m in &plan.moves {
            what = format!("改名 {} → {}", m.from, m.to);
            hook(step)?;
            let to = rel(dir, &m.to)?;
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("建不了 {}：{e}", p.display()))?;
            }
            store::move_new(&rel(dir, &m.from)?, &to)?;
            moved += 1;
            step += 1;
        }
        for (i, (e, ((was, old), _))) in plan.edits.iter().zip(&texts).enumerate() {
            what = format!("改 {} 里的引用", e.to);
            hook(step)?;
            let p = rel(dir, &e.to)?;
            // Last thing before the swap: the size, the time and the content as read (a write may keep the first two).
            if stamp(&p) != *was || std::fs::read(&p).ok().as_deref() != Some(old.as_bytes()) {
                return Err(format!("{} 在改名的时候被改了（多半是 Host 在写）；等 Host 空下来再运行", e.to));
            }
            store::rename_retry(&staging.join(i.to_string()), &p)?;
            replaced.push((e.file.clone(), i));
            step += 1;
        }
        what = format!("核对 {}", crate::config::FILE);
        hook(step)?;
        // The directories emptied go first: a config naming one is then caught.
        for old in [CREW_OLD, LAB_OLD] {
            remove_emptied(&dir.join(old), &empty_before);
        }
        config_ok(dir, &want)
    };
    let result = run();
    if let Err(e) = result {
        let mut left = Vec::new();
        // Moved back onto a name made meanwhile: not overwritten, both stay (review R4).
        let mut both: Vec<&Move> = Vec::new();
        for m in plan.moves[..moved].iter().rev() {
            let (Ok(from), Ok(to)) = (rel(dir, &m.from), rel(dir, &m.to)) else { continue };
            if let Some(p) = from.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if let Err(er) = store::move_new(&to, &from) {
                match std::fs::symlink_metadata(&from).is_ok() && std::fs::symlink_metadata(&to).is_ok() {
                    true => both.push(m),
                    false => left.push(er),
                }
            }
        }
        // Only the files put in place go back from the backup: the others were not written (and may have been by the
        // Host meanwhile).
        // One written again after it was put in place (the Host, meanwhile) is not put back over: it stays as it is,
        // the backup beside it (review M1).
        let mut kept: Vec<&str> = Vec::new();
        for (f, i) in &replaced {
            // One left at its new name (both are there): it goes back there, beside the one made meanwhile.
            let at = both.iter().find(|m| &m.from == f).map_or(f.as_str(), |m| m.to.as_str());
            if let (Ok(b), Ok(p)) = (rel(&backup, f), rel(dir, at)) {
                // Written again: there, and not what was put in place. Not there (it could not be moved back, said
                // above): the backup puts it back.
                if std::fs::read(&p).is_ok_and(|now| now != texts[*i].1.as_bytes()) {
                    kept.push(at);
                    continue;
                }
                if let Err(er) = copy_to(&b, &p) {
                    left.push(er);
                }
            }
        }
        let _ = std::fs::remove_dir_all(&staging);
        for d in &made {
            remove_emptied(d, &[]);
        }
        let mut back = match (left.is_empty(), both.is_empty() && kept.is_empty()) {
            (true, true) => format!("已恢复原样（备份在 {}）", backup.display()),
            (true, false) => format!("别的都恢复原样了（备份在 {}）", backup.display()),
            (false, _) => format!("恢复时又出错：{}；备份在 {}，请照它手动恢复", left.join("；"), backup.display()),
        };
        if !both.is_empty() {
            back += &format!("\n有 {} 个文件两份都在，没有互相覆盖，要你手动合：", both.len());
            for m in &both {
                back += &format!(
                    "\n- {from}（改名期间又出现的，多半是 Host 新写的）和 {to}（原来 {from} 的内容）：比一下两份，要留的合进 {from}，再删掉 {to}",
                    from = m.from,
                    to = m.to
                );
            }
        }
        if !kept.is_empty() {
            back += &format!("\n有 {} 个文件换上之后又被写过（多半是 Host），没拷回，留着现在的样子：", kept.len());
            for f in &kept {
                back += &format!("\n- {f}：改名前的样子在备份 {} 里，比一下，要留的合进 {f}", backup.join(f).display());
            }
        }
        return Err(failed(format!("第 {} 步（{what}）没做成：{e}。{back}", step + 1)));
    }
    let _ = std::fs::remove_dir_all(&staging);
    let warnings = after(dir, &s, &plan, &words).err().into_iter().collect();
    Ok(Applied::Done { plan, backup, warnings })
}

/// After the files: the rule files of the last round by their new names (the rename wakes nobody for them), the asks
/// with their words rewritten, and the next round told to tell the Host. The lock is held.
fn after(dir: &Path, s: &Store, plan: &Plan, words: &Words) -> Result<(), String> {
    use crate::round::{DECIDE, RULES};
    let mut errors = Vec::new();
    if let Some(old) = s.load::<crate::rules::Marks>(RULES) {
        let cfg = Config::load(dir)?;
        let new_key = |k: &str| plan.moves.iter().find(|m| m.from == k).map_or_else(|| k.to_string(), |m| m.to.clone());
        let mut marks: crate::rules::Marks = old.into_iter().map(|(k, v)| (new_key(&k), v)).collect();
        let touched: BTreeSet<&str> = plan.moves.iter().map(|m| m.to.as_str()).chain(plan.edits.iter().map(|e| e.to.as_str())).collect();
        for (k, v) in crate::rules::marks(dir, &cfg.watch_paths(dir)) {
            if touched.contains(k.as_str()) {
                marks.insert(k, v);
            }
        }
        if let Err(e) = s.save(RULES, &marks) {
            errors.push(e);
        }
    }
    if let Some(mut items) = s.load::<Vec<crate::decide::Item>>(DECIDE) {
        for i in &mut items {
            i.text = rewrite_with(&i.text, words).0;
        }
        if let Err(e) = s.save(DECIDE, &items) {
            errors.push(e);
        }
    }
    let st = NameState { reminded: true, renamed: true, tell: true, seen: Vec::new() };
    if let Err(e) = s.save(STATE, &st) {
        errors.push(e);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("文件都改好了，但巡检的记录没更新：{}", errors.join("；")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::round::{self, Patrol};
    use crate::time::Now;
    use std::collections::BTreeMap;

    fn at(h: u32, m: u32) -> Now {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        Now::at(d.and_hms_opt(h, m, 0).unwrap(), 2_000_000 + u64::from(h * 3600 + m * 60))
    }

    fn today() -> chrono::NaiveDate {
        chrono::Local::now().date_naive()
    }

    fn put(d: &Path, f: &str, s: &str) {
        let p = d.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    fn read(d: &Path, f: &str) -> String {
        std::fs::read_to_string(d.join(f)).unwrap_or_default()
    }

    /// Every file and directory under `d` but `.rapp-host/`, with the bytes of the files.
    fn snapshot(d: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
        fn walk(root: &Path, p: &Path, m: &mut BTreeMap<String, Option<Vec<u8>>>) {
            for e in std::fs::read_dir(p).unwrap().flatten() {
                let path = e.path();
                let key = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                if key == ".rapp-host" {
                    continue;
                }
                if path.is_dir() {
                    m.insert(key + "/", None);
                    walk(root, &path, m);
                } else {
                    m.insert(key, Some(std::fs::read(&path).unwrap()));
                }
            }
        }
        let mut m = BTreeMap::new();
        walk(d, d, &mut m);
        m
    }

    /// A Host directory as this Mac had it before: every name Chinese, `rapp-host.json` naming them.
    fn old_host() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        put(
            d,
            "rapp-host.json",
            r#"{"version": 1, "files": {"decide": "等你定.md", "status": "现状.md", "log": "实验/巡检日志.md"}, "watch": ["巡检清单.md", "角色说明.md", "责任清单.md", "CLAUDE.md", ".claude/skills", "rapp-host.json"]}"#,
        );
        put(d, "CLAUDE.md", "# Host\n\n先读 现状.md 和 等你定.md。等你定第 2 条要看。\n派活前写 派活/<名>-任务单.md，日志在 实验/巡检日志.md，日报是 实验/日报-2026-12-10.md。\n笔记：实验/监看-A.md。\n");
        put(d, "角色说明.md", "# 角色说明\n改 责任清单.md、脾气.md 之前先问。\n");
        put(d, "责任清单.md", "# 责任清单\n");
        put(d, "脾气.md", "# 脾气\n");
        put(d, "巡检清单.md", "# 巡检清单\n");
        put(d, "等你定.md", "# 等你定\n\n- [x] 一 答复：好\n- [ ] 二（见 现状.md）\n");
        put(d, "现状.md", "# 现状\n\n- 最近一次巡检：2026-12-10 09:00 JST\n- 手上的事：\n  1. 做 A。\n");
        put(d, "经验.md", "# 经验\n");
        put(d, "责任账.md", "# 责任账\n");
        put(d, "派活/a-任务单.md", "目标：见 等你定.md\n");
        put(d, "派活/a-交付总结.md", "结果：好\n");
        put(d, "实验/巡检日志.md", "2026-12-10 09:00 JST | 1 | 等你定.md 第 2 条没答复（rapp） | 没发\n");
        put(d, "实验/日报-2026-12-10.md", "日报\n");
        put(d, "实验/已发.md", "patrol | 12-10 08:53 | a | {\"sink\":true}\n");
        put(d, "实验/监看-A.md", "看 现状.md\n");
        put(d, "实验/巡检日志-A.md", "旧实验\n");
        put(d, ".claude/skills/x/SKILL.md", "读 巡检清单.md\n");
        put(d, "state/s.json", "{\"f\": \"等你定.md\"}");
        put(d, "bin/host", "cat 等你定.md\n");
        t
    }

    fn mv(from: &str, to: &str) -> Move {
        Move { from: from.into(), to: to.into() }
    }

    #[test]
    fn rewrite_names_with_a_suffix_or_a_slash_only() {
        assert_eq!(rewrite("写进等你定.md；等你定第 2 条", &[]), ("写进ASK.md；等你定第 2 条".to_string(), 1));
        assert_eq!(rewrite("实验/巡检日志.md 和 巡检日志.md", &[]).0, "log/patrol.md 和 log/patrol.md");
        assert_eq!(rewrite("实验/已发.md、已发.md", &[]).0, "lab/sent.md、lab/sent.md");
        assert_eq!(rewrite("实验/日报-2026-12-10.md 日报-2026-12-11.md 日报-YYYY", &[]).0, "log/daily-2026-12-10.md daily-2026-12-11.md 日报-YYYY");
        assert_eq!(rewrite("派活/a-任务单.md、b-交付总结.md", &[]).0, "crew/a-task.md、b-report.md");
        assert_eq!(rewrite("实验/监看-A.md", &[]).0, "lab/监看-A.md");
        // A name of the directory that only ends like an old one stays.
        assert_eq!(rewrite("巡检经验.md 和 经验.md", &["巡检经验.md".into()]), ("巡检经验.md 和 LESSONS.md".to_string(), 1));
        assert_eq!(rewrite("没有旧名", &[]), ("没有旧名".to_string(), 0));
        for (new, old) in DOCS {
            assert_eq!(rewrite(old, &[]).0, new);
        }
    }

    /// Acceptance 3: the list, and not a byte changed.
    #[test]
    fn plan_lists_and_changes_nothing() {
        let t = old_host();
        let before = snapshot(t.path());
        let p = plan(t.path()).unwrap();
        assert_eq!(snapshot(t.path()), before);
        for m in [
            mv("等你定.md", "ASK.md"),
            mv("角色说明.md", "MISSION.md"),
            mv("责任账.md", "RECORD.md"),
            mv("派活/a-任务单.md", "crew/a-task.md"),
            mv("派活/a-交付总结.md", "crew/a-report.md"),
            mv("实验/巡检日志.md", "log/patrol.md"),
            mv("实验/日报-2026-12-10.md", "log/daily-2026-12-10.md"),
            mv("实验/已发.md", "lab/sent.md"),
            mv("实验/监看-A.md", "lab/监看-A.md"),
        ] {
            assert!(p.moves.contains(&m), "{m:?} in {:?}", p.moves);
        }
        assert_eq!(p.moves.len(), 15, "{:?}", p.moves);
        let count = |f: &str| p.edits.iter().find(|e| e.file == f).map(|e| e.count);
        assert_eq!(count("CLAUDE.md"), Some(7));
        assert_eq!(count("rapp-host.json"), Some(6));
        assert_eq!(count("等你定.md"), Some(1));
        assert_eq!(count(".claude/skills/x/SKILL.md"), Some(1));
        assert_eq!(count("派活/a-任务单.md"), Some(1));
        assert_eq!(count("实验/监看-A.md"), Some(1));
        assert_eq!(count("实验/巡检日志.md"), None, "the log is not edited");
        assert!(p.edits.iter().all(|e| !e.file.starts_with("state/") && !e.file.starts_with("bin/")));
        assert_eq!(p.unknown, [mv("实验/巡检日志-A.md", "lab/巡检日志-A.md"), mv("实验/监看-A.md", "lab/监看-A.md")]);
        assert!(p.conflicts.is_empty());
    }

    /// Acceptance 4.
    #[test]
    fn apply_renames_and_rewrites() {
        let t = old_host();
        let d = t.path();
        let bin = read(d, "bin/host");
        let done = apply(d, "20261211-090000").unwrap();
        let Applied::Done { plan: p, backup, .. } = done else { panic!("nothing done") };
        assert_eq!(p.moves.len(), 15);
        for (new, old) in DOCS {
            assert!(d.join(new).is_file() && !d.join(old).exists(), "{new}");
        }
        assert!(!d.join("派活").exists() && !d.join("实验").exists());
        assert_eq!(read(d, "crew/a-task.md"), "目标：见 ASK.md\n");
        assert_eq!(read(d, "log/daily-2026-12-10.md"), "日报\n");
        assert!(read(d, "log/patrol.md").contains("等你定.md 第 2 条"), "the log is left as it was");
        assert_eq!(read(d, "lab/监看-A.md"), "看 STATUS.md\n");
        let claude = read(d, "CLAUDE.md");
        assert!(!claude.contains("等你定.md") && claude.contains("等你定第 2 条") && claude.contains("crew/<名>-task.md"), "{claude}");
        let cfg = crate::Config::load(d).unwrap();
        assert_eq!(cfg.files.decide.as_deref(), Some("ASK.md"));
        assert_eq!(cfg.files.log.as_deref(), Some("log/patrol.md"));
        assert_eq!(cfg.watch[..3], ["PATROL.md", "MISSION.md", "CORE.md"]);
        assert_eq!(read(d, "bin/host"), bin);
        assert_eq!(read(d, "state/s.json"), "{\"f\": \"等你定.md\"}");
        assert!(backup.starts_with(d.join(".rapp-host")));
        assert!(backup.file_name().unwrap().to_string_lossy().starts_with("rename-backup-"));
        assert_eq!(std::fs::read_to_string(backup.join("等你定.md")).unwrap(), "# 等你定\n\n- [x] 一 答复：好\n- [ ] 二（见 现状.md）\n");
        assert!(std::fs::read_to_string(backup.join("CLAUDE.md")).unwrap().contains("等你定.md"));
        // Nothing left to do.
        assert!(matches!(apply(d, "20261211-090100").unwrap(), Applied::Nothing));
    }

    /// Acceptance 5: a step that fails puts everything back.
    #[test]
    fn a_failed_step_restores_all() {
        for fail in [0, 1, 7, 14, 15, 20, 22] {
            let t = old_host();
            let before = snapshot(t.path());
            let e = apply_with(t.path(), "20261211-090000", &mut |n| if n == fail { Err("注入".into()) } else { Ok(()) }).expect_err("fails");
            assert!(matches!(&e, ApplyError::Failed(m) if m.contains("恢复")), "{fail}: {e:?}");
            assert_eq!(snapshot(t.path()), before, "step {fail}");
        }
    }

    /// Acceptance 6: a new name there already: nothing is done.
    #[test]
    fn a_conflict_stops_it() {
        let t = old_host();
        put(t.path(), "ASK.md", "新的\n");
        let before = snapshot(t.path());
        let p = plan(t.path()).unwrap();
        assert_eq!(p.conflicts, [mv("等你定.md", "ASK.md")]);
        let e = apply(t.path(), "20261211-090000").err().unwrap();
        assert!(matches!(e, ApplyError::Conflicts(ref p) if p.conflicts.len() == 1), "{e:?}");
        assert_eq!(snapshot(t.path()), before);
        assert!(!t.path().join(".rapp-host").exists(), "nothing is written, not even the lock");
    }

    fn round(d: &Path, now: Now) -> Vec<String> {
        let p = Patrol::begin(d, now, "cli").unwrap();
        let mut r = p.round(Ok(vec![]));
        for e in &mut r.emits {
            e.sent(true, "{}".into());
        }
        p.finish(r, false, false).unwrap().wakes
    }

    /// Acceptance 6b.
    #[test]
    fn after_the_rename_the_host_is_told_once_and_old_names_coming_back_wake_it() {
        let t = old_host();
        let d = t.path();
        round::init(d, &[], "host", today()).unwrap();
        // Reminded already before the rename.
        assert_eq!(round(d, at(9, 0)), [REMIND]);
        apply(d, "20261211-091000").unwrap();
        assert_eq!(round::view_rules(d).unwrap(), Vec::<String>::new());
        assert_eq!(round(d, at(9, 15)), [RENAMED]);
        assert!(round(d, at(9, 30)).is_empty());
        put(d, "等你定.md", "- [ ] 新\n");
        assert_eq!(round(d, at(9, 45)), [again("等你定.md", "ASK.md")]);
        assert!(round(d, at(10, 0)).is_empty());
        std::fs::remove_file(d.join("等你定.md")).unwrap();
        assert!(round(d, at(10, 15)).is_empty());
        put(d, "等你定.md", "- [ ] 又来\n");
        assert_eq!(round(d, at(10, 30)), [again("等你定.md", "ASK.md")]);
        // The answered item of before is not taken for a new answer.
        assert!(read(d, "log/patrol.md").contains("ASK.md"));
    }

    /// Acceptance 2: the old names by default, reminded once.
    #[test]
    fn old_names_by_default_remind_once() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        put(d, "rapp-host.json", "{}");
        put(d, "等你定.md", "- [ ] 一\n");
        put(d, "现状.md", "- 最近一次巡检：x\n- 手上的事：\n  1. A\n");
        put(d, "实验/巡检日志.md", "# 日志\n");
        round::init(d, &[], "host", today()).unwrap();
        assert_eq!(round(d, at(9, 0)), [REMIND]);
        assert!(round(d, at(9, 15)).is_empty());
        assert!(read(d, "实验/巡检日志.md").lines().count() >= 3, "{}", read(d, "实验/巡检日志.md"));
        assert!(read(d, "现状.md").contains("2026-12-11 09:15"));
        assert!(!d.join("log").exists() && !d.join("ASK.md").exists());
    }

    /// Acceptance 6c: the old names written in rapp-host.json.
    #[test]
    fn old_names_written_remind_once() {
        let t = old_host();
        round::init(t.path(), &[], "host", today()).unwrap();
        assert_eq!(round(t.path(), at(9, 0)), [REMIND]);
        assert!(round(t.path(), at(9, 15)).is_empty());
    }

    #[test]
    fn english_names_remind_nobody() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "rapp-host.json", "{}");
        crate::scaffold::scaffold(t.path()).unwrap();
        round::init(t.path(), &[], "host", today()).unwrap();
        assert!(round(t.path(), at(9, 0)).is_empty());
        // Both there, by hand: the old one is said once.
        put(t.path(), "现状.md", "旧\n");
        assert_eq!(round(t.path(), at(9, 15)), [again("现状.md", "STATUS.md")]);
        assert!(round(t.path(), at(9, 30)).is_empty());
    }

    #[test]
    fn init_says_the_old_names_in_use() {
        let t = old_host();
        let i = round::init(t.path(), &[], "host", today()).unwrap();
        assert_eq!(i.old_names, ["等你定.md", "现状.md", "实验/巡检日志.md", "巡检清单.md", "角色说明.md", "责任清单.md"]);
        let t = tempfile::tempdir().unwrap();
        assert!(round::init(t.path(), &[], "host", today()).unwrap().old_names.is_empty());
    }

    fn no_hook() -> impl FnMut(usize) -> Result<(), String> {
        |_| Ok(())
    }

    /// Review C1: a file in a subdirectory named as an old document does not keep the top one's references.
    #[test]
    fn an_old_name_in_a_subdirectory_does_not_stop_the_top_ones() {
        let t = old_host();
        let d = t.path();
        put(d, "实验/现状.md", "旧现状\n");
        put(d, "派活/等你定.md", "旧问题\n");
        let claude = read(d, "CLAUDE.md") + "旧现状在 实验/现状.md。\n";
        put(d, "CLAUDE.md", &claude);
        let p = plan(d).unwrap();
        assert!(p.edits.iter().any(|e| e.file == "rapp-host.json" && e.count == 6), "{:?}", p.edits);
        let mut hook = no_hook();
        apply_with(d, "t", &mut hook).unwrap();
        let cfg = crate::Config::load(d).unwrap();
        assert_eq!((cfg.files.decide.as_deref(), cfg.files.status.as_deref()), (Some("ASK.md"), Some("STATUS.md")));
        let claude = read(d, "CLAUDE.md");
        assert!(claude.contains("先读 STATUS.md 和 ASK.md") && claude.contains("旧现状在 lab/现状.md。"), "{claude}");
        assert_eq!((read(d, "lab/现状.md"), read(d, "crew/等你定.md")), ("旧现状\n".to_string(), "旧问题\n".to_string()));
    }

    /// Review C1: after the change every file the config names that was there is there.
    #[test]
    fn the_config_is_checked_after() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "rapp-host.json", r#"{"files": {"decide": "ASK.md"}}"#);
        assert!(config_ok(t.path(), &["ASK.md".into()]).unwrap_err().contains("ASK.md"));
        put(t.path(), "ASK.md", "");
        assert!(config_ok(t.path(), &["ASK.md".into()]).is_ok());
    }

    /// Review I1: two new names that differ only in case are a conflict.
    #[test]
    fn names_differing_in_case_conflict() {
        let t = old_host();
        put(t.path(), "派活/A-task.md", "B\n");
        let before = snapshot(t.path());
        let p = scan_with(t.path(), &|_| true).unwrap().0;
        assert_eq!(p.conflicts, [mv("派活/a-任务单.md", "crew/a-task.md")]);
        // Where the file system tells cases apart, only the same name is one (review R3).
        let p = scan_with(t.path(), &|_| false).unwrap().0;
        assert!(p.conflicts.is_empty(), "{:?}", p.conflicts);
        assert!(p.moves.contains(&mv("派活/A-task.md", "crew/A-task.md")) && p.moves.contains(&mv("派活/a-任务单.md", "crew/a-task.md")));
        if case_blind(t.path()) {
            assert!(matches!(apply(t.path(), "t"), Err(ApplyError::Conflicts(_))));
            assert_eq!(snapshot(t.path()), before);
        }
    }

    /// The file system is asked, by a name that is there, in the other case.
    #[test]
    fn case_blindness_is_asked() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "Probe.md", "x");
        let truth = std::fs::symlink_metadata(t.path().join("pROBE.MD")).is_ok();
        assert_eq!(case_blind(t.path()), truth);
        assert_eq!(case_blind(&t.path().join("not/yet/there.md")), truth, "the nearest directory that is there");
        assert_eq!(snapshot(t.path()).len(), 1, "nothing is written to ask");
    }

    /// Review R4: a file put back finds one of its old name made meanwhile: both stay, and the message says where and
    /// what to do.
    #[test]
    fn both_copies_left_are_named() {
        let t = old_host();
        let d = t.path().to_path_buf();
        let mut hook = |_: usize| {
            if d.join("ASK.md").exists() {
                std::fs::write(d.join("等你定.md"), "Host 新写的\n").unwrap();
                return Err("注入".to_string());
            }
            Ok(())
        };
        let e = apply_with(&d, "t", &mut hook).expect_err("fails");
        let ApplyError::Failed(m) = &e else { panic!("{e:?}") };
        assert!(m.contains("两份都在") && m.contains("等你定.md") && m.contains("ASK.md") && m.contains("合进"), "{m}");
        assert_eq!(read(&d, "等你定.md"), "Host 新写的\n");
        assert!(read(&d, "ASK.md").starts_with("# 等你定"));
        // Late, its references rewritten already: what goes back from the backup goes beside it, not over it.
        let t = old_host();
        let d = t.path().to_path_buf();
        let was = read(&d, "等你定.md");
        let mut hook = |n: usize| {
            if n == 22 {
                std::fs::write(d.join("等你定.md"), "Host 新写的\n").unwrap();
                return Err("注入".to_string());
            }
            Ok(())
        };
        let e = apply_with(&d, "t", &mut hook).expect_err("fails");
        assert!(matches!(&e, ApplyError::Failed(m) if m.contains("两份都在")), "{e:?}");
        assert_eq!(read(&d, "等你定.md"), "Host 新写的\n");
        assert_eq!(read(&d, "ASK.md"), was);
    }

    /// Review M1: a file put in place and written by the Host after that is not put back over; the message says so.
    #[test]
    fn a_file_written_after_its_swap_is_kept() {
        let t = old_host();
        let d = t.path().to_path_buf();
        let mut hook = |n: usize| {
            if n == 16 {
                let now = read(&d, "CLAUDE.md");
                std::fs::write(d.join("CLAUDE.md"), format!("{now}Host 刚写的一行\n")).unwrap();
                return Err("注入".to_string());
            }
            Ok(())
        };
        let e = apply_with(&d, "t", &mut hook).expect_err("fails");
        let ApplyError::Failed(m) = &e else { panic!("{e:?}") };
        assert!(m.contains("CLAUDE.md") && m.contains("又被写过") && m.contains("rename-backup-t"), "{m}");
        assert!(read(&d, "CLAUDE.md").ends_with("Host 刚写的一行\n"));
        assert_eq!(read(&d, ".rapp-host/rename-backup-t/CLAUDE.md").lines().next(), Some("# Host"));
    }

    /// Review N3: a file that could not be moved back (gone meanwhile) is not said to have been written again; it is
    /// put back from the backup.
    #[test]
    fn a_file_gone_meanwhile_is_not_called_written() {
        let t = old_host();
        let d = t.path().to_path_buf();
        let was = read(&d, "等你定.md");
        let mut hook = |n: usize| {
            if n == 22 {
                std::fs::remove_file(d.join("ASK.md")).unwrap();
                return Err("注入".to_string());
            }
            Ok(())
        };
        let e = apply_with(&d, "t", &mut hook).expect_err("fails");
        let ApplyError::Failed(m) = &e else { panic!("{e:?}") };
        assert!(!m.contains("又被写过") && m.contains("恢复时又出错"), "{m}");
        assert_eq!(read(&d, "等你定.md"), was);
    }

    /// Review I2 again: a write that keeps the size and the time is still seen, by the content, just before the swap.
    #[test]
    fn a_write_with_the_same_size_and_time_is_seen() {
        let t = old_host();
        let d = t.path().to_path_buf();
        let p = d.join("CLAUDE.md");
        let mut done = false;
        let mut hook = |_: usize| {
            if !done && d.join("ASK.md").exists() {
                done = true;
                let m = std::fs::metadata(&p).unwrap().modified().unwrap();
                let text = std::fs::read_to_string(&p).unwrap().replacen("Host", "HOST", 1);
                std::fs::write(&p, &text).unwrap();
                std::fs::File::options().write(true).open(&p).unwrap().set_modified(m).unwrap();
            }
            Ok(())
        };
        let e = apply_with(&d, "t", &mut hook).expect_err("stops");
        assert!(matches!(&e, ApplyError::Failed(m) if m.contains("被改了")), "{e:?}");
        assert!(read(&d, "CLAUDE.md").starts_with("# HOST"));
    }

    /// Review I1: a new name that shows up after the scan is not overwritten.
    #[test]
    fn a_name_made_meanwhile_is_not_overwritten() {
        let t = old_host();
        let d = t.path().to_path_buf();
        let mut before = snapshot(&d);
        let mut hook = |n: usize| {
            if n == 0 {
                std::fs::write(d.join("CORE.md"), "别人的\n").unwrap();
            }
            Ok(())
        };
        let e = apply_with(&d, "t", &mut hook).expect_err("stops");
        assert!(matches!(&e, ApplyError::Failed(m) if m.contains("CORE.md")), "{e:?}");
        assert_eq!(read(&d, "CORE.md"), "别人的\n");
        before.insert("CORE.md".into(), Some("别人的\n".as_bytes().to_vec()));
        assert_eq!(snapshot(&d), before);
    }

    /// Review I2: what the Host writes meanwhile is not lost.
    #[test]
    fn a_file_written_meanwhile_stops_it_and_is_kept() {
        let t = old_host();
        let d = t.path().to_path_buf();
        let mut before = snapshot(&d);
        let mut hook = |n: usize| {
            if n == 15 {
                std::thread::sleep(std::time::Duration::from_millis(20));
                std::fs::write(d.join("CLAUDE.md"), "Host 刚写的，等你定.md\n").unwrap();
            }
            Ok(())
        };
        let e = apply_with(&d, "t", &mut hook).expect_err("stops");
        assert!(matches!(&e, ApplyError::Failed(m) if m.contains("被改了")), "{e:?}");
        assert_eq!(read(&d, "CLAUDE.md"), "Host 刚写的，等你定.md\n");
        before.insert("CLAUDE.md".into(), Some("Host 刚写的，等你定.md\n".as_bytes().to_vec()));
        assert_eq!(snapshot(&d), before);
    }

    /// Review M1, M2, M6: empty directories stay, suffixed old names move as they are, other Chinese names are left.
    #[test]
    fn empty_dirs_suffixes_and_other_names() {
        let t = old_host();
        let d = t.path();
        std::fs::create_dir_all(d.join("实验/空的/更深")).unwrap();
        put(d, "实验/巡检日志.md.old", "旧\n");
        put(d, "实验/sub/f.md", "f\n");
        put(d, "docs/巡检经验.md", "e\n");
        let claude = read(d, "CLAUDE.md") + "见 实验/巡检日志.md.old 和 docs/巡检经验.md。\n";
        put(d, "CLAUDE.md", &claude);
        apply(d, "t").unwrap();
        assert!(d.join("实验/空的/更深").is_dir(), "empty ones stay");
        assert!(!d.join("实验/sub").exists() && d.join("lab/sub/f.md").is_file());
        assert_eq!(read(d, "lab/巡检日志.md.old"), "旧\n");
        assert!(read(d, "CLAUDE.md").contains("见 lab/巡检日志.md.old 和 docs/巡检经验.md。"), "{}", read(d, "CLAUDE.md"));
    }

    /// Review M3: links are not moved; they stop it.
    #[cfg(unix)]
    #[test]
    fn links_stop_it() {
        let t = old_host();
        std::os::unix::fs::symlink("../等你定.md", t.path().join("实验/x.md")).unwrap();
        let before = snapshot(t.path());
        let p = plan(t.path()).unwrap();
        assert_eq!(p.links, ["实验/x.md"]);
        assert!(matches!(apply(t.path(), "t"), Err(ApplyError::Conflicts(_))));
        assert_eq!(snapshot(t.path()), before);
    }

    /// Review M5: the state it rewrites is in the backup too.
    #[test]
    fn the_backup_has_the_state() {
        let t = old_host();
        round::init(t.path(), &[], "host", today()).unwrap();
        let env = std::fs::read(t.path().join(".rapp-host/env.json")).unwrap();
        let Applied::Done { backup, .. } = apply(t.path(), "t").unwrap() else { panic!() };
        assert_eq!(std::fs::read(backup.join(".rapp-host/env.json")).unwrap(), env);
        assert!(backup.join(".rapp-host/decide.json").is_file());
    }

    /// Re-review R1, R2: a directory the watch list names goes along with the directory.
    #[test]
    fn watched_directories_follow() {
        let t = old_host();
        let d = t.path();
        put(d, "rapp-host.json", r#"{"files": {"decide": "等你定.md"}, "watch": ["派活", "实验/规则", "巡检清单.md"]}"#);
        put(d, "实验/规则/r.md", "r\n");
        let p = plan(d).unwrap();
        assert!(p.edits.iter().any(|e| e.file == "rapp-host.json" && e.count == 4), "{:?}", p.edits);
        apply(d, "t").unwrap();
        let cfg = crate::Config::load(d).unwrap();
        assert_eq!(cfg.watch, ["crew", "lab/规则", "PATROL.md"]);
        assert!(d.join("lab/规则/r.md").is_file() && !d.join("派活").exists() && d.join("crew").is_dir());
    }

    /// Re-review R2: the check looks at directories too, after the emptied ones are gone.
    #[test]
    fn the_config_check_looks_at_directories() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "rapp-host.json", r#"{"watch": ["crew"]}"#);
        assert!(config_ok(t.path(), &["crew".into()]).is_err());
        std::fs::create_dir_all(t.path().join("crew")).unwrap();
        assert!(config_ok(t.path(), &["crew".into()]).is_ok());
    }
}
