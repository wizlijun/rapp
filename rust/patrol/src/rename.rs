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
    /// Moves whose new name is there already (or taken by another): with one, nothing is done.
    pub conflicts: Vec<Move>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.edits.is_empty() && self.conflicts.is_empty()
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

/// `text` with the old names put in the new ones, and how many. A name of `keep` starting somewhere is left whole:
/// names in the directory not in the table that end like one that is.
pub fn rewrite(text: &str, keep: &[String]) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let (mut i, mut n) = (0, 0);
    'next: while i < text.len() {
        let rest = &text[i..];
        for k in keep {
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
        // Not inside a name written in letters: `x等你定.md` is another file.
        let glued = text[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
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

/// The files under `dir`/`sub` (links as files, not followed), as paths from `dir` with `/`.
fn files_under(dir: &Path, sub: &str) -> Vec<String> {
    fn walk(p: &Path, key: &str, depth: usize, out: &mut Vec<String>) {
        let Ok(meta) = std::fs::symlink_metadata(p) else { return };
        if meta.is_dir() {
            if depth > 16 {
                return;
            }
            let Ok(rd) = std::fs::read_dir(p) else { return };
            for e in rd.flatten() {
                walk(&e.path(), &format!("{key}/{}", e.file_name().to_string_lossy()), depth + 1, out);
            }
        } else {
            out.push(key.to_string());
        }
    }
    let mut out = Vec::new();
    walk(&dir.join(sub), sub, 0, &mut out);
    out.sort();
    out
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

fn is_file(dir: &Path, p: &str) -> bool {
    rel(dir, p).is_ok_and(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
}

/// The plan, and the names left whole when rewriting.
fn scan(dir: &Path) -> Result<(Plan, Vec<String>), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("读不了 {}：{e}", dir.display()))?;
    let mut top: Vec<(String, bool)> = rd
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir())))
        .collect();
    top.sort();
    let mut p = Plan::default();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut add = |p: &mut Plan, from: String, to: String| {
        let m = Move { from, to };
        if there(dir, &m.to) || !taken.insert(m.to.clone()) {
            p.conflicts.push(m);
        } else {
            p.moves.push(m);
        }
    };
    for (new, old) in DOCS {
        if is_file(dir, old) {
            add(&mut p, old.into(), new.into());
        }
    }
    for f in files_under(dir, CREW_OLD).into_iter().filter(|f| f != CREW_OLD) {
        let to = crew_to(&f);
        add(&mut p, f, to);
    }
    for f in files_under(dir, LAB_OLD).into_iter().filter(|f| f != LAB_OLD) {
        let to = lab_to(&f);
        add(&mut p, f, to);
    }
    if is_file(dir, SENT_OLD) {
        add(&mut p, SENT_OLD.into(), SENT.into());
    }
    // Chinese names not in the table: of the files moved, of those in crew/ and lab/, and at the top.
    for m in p.moves.iter().chain(&p.conflicts) {
        if chinese(base(&m.to)) {
            p.unknown.push(m.clone());
        }
    }
    for sub in ["crew", "lab"] {
        for f in files_under(dir, sub).into_iter().filter(|f| f != sub && chinese(base(f))) {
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
    let keep: Vec<String> = {
        let mut k: Vec<String> = p.unknown.iter().map(|m| base(&m.to).to_string()).collect();
        k.sort();
        k.dedup();
        k
    };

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
        let (_, count) = rewrite(&text, &keep);
        if count > 0 {
            let to = p.moves.iter().find(|m| m.from == f).map_or_else(|| f.clone(), |m| m.to.clone());
            p.edits.push(Edit { file: f, to, count });
        }
    }
    Ok((p, keep))
}

/// What `rapp host rename` would do in `dir`; nothing is written.
pub fn plan(dir: &Path) -> Result<Plan, String> {
    scan(dir).map(|(p, _)| p)
}

/// `rapp host rename --yes`: holds the patrol's lock, backs up every file it touches in
/// `.rapp-host/rename-backup-<tag>/`, renames, rewrites, and tells the next round. Any step that fails puts it all back.
pub fn apply(dir: &Path, tag: &str) -> Result<Applied, ApplyError> {
    apply_failing(dir, tag, None)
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

/// Removes the empty directories under and including `p`.
fn remove_empty(p: &Path) {
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            if std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir()) {
                remove_empty(&e.path());
            }
        }
    }
    let _ = std::fs::remove_dir(p);
}

fn apply_failing(dir: &Path, tag: &str, fail: Option<usize>) -> Result<Applied, ApplyError> {
    let failed = ApplyError::Failed;
    Config::load(dir).map_err(failed)?;
    let s = Store::of(dir);
    let _lock = s.lock_wait(LOCK_WAIT).map_err(failed)?;
    let (plan, keep) = scan(dir).map_err(failed)?;
    if !plan.conflicts.is_empty() {
        return Err(ApplyError::Conflicts(plan));
    }
    if plan.moves.is_empty() && plan.edits.is_empty() {
        return Ok(Applied::Nothing);
    }
    let path = |p: &str| rel(dir, p).map_err(ApplyError::Failed);
    // The new text of each file, and rapp-host.json read back before anything is touched.
    let mut texts = Vec::new();
    for e in &plan.edits {
        let old = std::fs::read_to_string(path(&e.file)?).map_err(|er| failed(format!("读不了 {}：{er}", e.file)))?;
        texts.push(rewrite(&old, &keep).0);
    }
    for (e, t) in plan.edits.iter().zip(&texts) {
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
        let _ = std::fs::remove_dir_all(&staging);
        for (i, t) in texts.iter().enumerate() {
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
    // Moves done: the first `step` of them.
    let mut step = 0;
    let mut what = String::new();
    let run = |step: &mut usize, what: &mut String| -> Result<(), String> {
        let hit = |n: usize| if fail == Some(n) { Err("（测试）这一步故意失败".to_string()) } else { Ok(()) };
        for m in &plan.moves {
            *what = format!("改名 {} → {}", m.from, m.to);
            hit(*step)?;
            let to = rel(dir, &m.to)?;
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("建不了 {}：{e}", p.display()))?;
            }
            store::rename_retry(&rel(dir, &m.from)?, &to)?;
            *step += 1;
        }
        for (i, e) in plan.edits.iter().enumerate() {
            *what = format!("改 {} 里的引用", e.to);
            hit(*step)?;
            store::rename_retry(&staging.join(i.to_string()), &rel(dir, &e.to)?)?;
            *step += 1;
        }
        Ok(())
    };
    if let Err(e) = run(&mut step, &mut what) {
        let mut left = Vec::new();
        for m in plan.moves[..step.min(plan.moves.len())].iter().rev() {
            let (Ok(from), Ok(to)) = (rel(dir, &m.from), rel(dir, &m.to)) else { continue };
            if let Some(p) = from.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if let Err(er) = store::rename_retry(&to, &from) {
                left.push(er);
            }
        }
        for f in &saved {
            if let (Ok(b), Ok(p)) = (rel(&backup, f), rel(dir, f)) {
                if let Err(er) = copy_to(&b, &p) {
                    left.push(er);
                }
            }
        }
        let _ = std::fs::remove_dir_all(&staging);
        for d in &made {
            remove_empty(d);
        }
        let back = if left.is_empty() {
            format!("已按备份恢复原样（备份在 {}）", backup.display())
        } else {
            format!("恢复时又出错：{}；备份在 {}，请照它手动恢复", left.join("；"), backup.display())
        };
        return Err(failed(format!("第 {} 步（{what}）没做成：{e}。{back}", step + 1)));
    }
    let _ = std::fs::remove_dir_all(&staging);
    for old in [CREW_OLD, LAB_OLD] {
        remove_empty(&dir.join(old));
    }
    let warnings = after(dir, &s, &plan, &keep).err().into_iter().collect();
    Ok(Applied::Done { plan, backup, warnings })
}

/// After the files: the rule files of the last round by their new names (the rename wakes nobody for them), the asks
/// with their words rewritten, and the next round told to tell the Host. The lock is held.
fn after(dir: &Path, s: &Store, plan: &Plan, keep: &[String]) -> Result<(), String> {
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
            i.text = rewrite(&i.text, keep).0;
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
        for fail in [0, 1, 7, 14, 15, 20] {
            let t = old_host();
            let before = snapshot(t.path());
            let e = apply_failing(t.path(), "20261211-090000", Some(fail)).expect_err("fails");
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
        assert!(!t.path().join(".rapp-host").exists() || std::fs::read_dir(t.path().join(".rapp-host")).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with("rename-")));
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
}
