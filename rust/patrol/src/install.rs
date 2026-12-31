//! `rapp host install` (spec §9): the Host's skills, kept once in the repository and built into the command, written
//! the way each harness reads them (`tools::TOOLS`; one not in the table reads `AGENTS.md`).

use crate::{jsonc, store};
use crate::tools::{self, Skills};
use std::path::{Path, PathBuf};

/// The skills, as the repository has them: front matter (`name`, `description`), then the text.
pub const SKILLS: [&str; 9] = [
    include_str!("../../../integrations/host/rapp-host-patrol.md"),
    include_str!("../../../integrations/host/rapp-host-dispatch.md"),
    include_str!("../../../integrations/host/rapp-host-who.md"),
    include_str!("../../../integrations/host/rapp-host-maze.md"),
    // Self-appearance spec 2026-12-28 §10.2: dressing up, drawing one, checking one; every Host gets all three.
    include_str!("../../../integrations/host/rapp-host-look.md"),
    include_str!("../../../integrations/host/rapp-host-draw.md"),
    include_str!("../../../integrations/host/rapp-host-review.md"),
    include_str!("../../../integrations/host/rapp-host-face.md"),
    // Security patrol spec 2026-12-28 §5.3, §7.6: the security crew, for the Host that opens it and the crew itself.
    include_str!("../../../integrations/host/rapp-host-sec.md"),
];

/// Every text of the skills rApp has shipped, by `digest`: every version of the skill files in the repository's history,
/// merges and other branches included (`git log --all -m --raw`, 2026-12-11): what an older
/// rApp wrote, before install kept a record of it, is still told from one the user changed. A skill changed: its new
/// tag goes here too (`the_skills_are_shipped`).
const SHIPPED: [&str; 87] = [
    "dfe5331a0875b983",
    "b95be32fb11e9b09",
    "5a9e88a2c8694a98",
    "1407ca7593e8926f",
    "243706855b1c076c",
    "f842238ac1d89c9d",
    "58766ab5eb512982",
    "681597e70d2c37d1",
    "a89df0c2efd0d562",
    "5fb5e82d238ca167",
    "4a44e5b4c7937328",
    "4d9124e9caa4432e",
    "c10e46dbd628b3d3",
    "69bfb3a2e133b7bd",
    "77eb6820aa9945cc",
    "608cf334348fed1e",
    "b916da30c60c4363",
    "41429fa1064e480c",
    "343156c023d35ab2",
    "67969ffa85ce6cd2",
    "0824f4665a0f387a",
    "f8e34ba731e7561f",
    "02e516df980168d1",
    "276037941bbfa7c1",
    "559de1fc8634ff6c",
    "824b5ae3dbad738b",
    "a73d0a2ea0c2df0b",
    "3b20bc22ac65263f",
    "5a7e5d4a609bc140",
    "521ca02c89d65023",
    "2f7ea9e01cd71da0",
    "f7b6d4deb91d7b0a",
    "70065acba254f4c4",
    "35aa78092482dc68",
    "9ccee7478dd70569",
    "576be3471c276385",
    "39b5aaa6b58d63f1",
    "7ce6513e9541fc27",
    "2029d0ed9c902ee4",
    "7825e82a466cfe74",
    "e879a2ce74e8a76b",
    "8aacea80ed0d2e59",
    "55555716af0d5943",
    "46acff70a9e0a097",
    "7eebb1c13e9f7fc9",
    "88006201d2927380",
    "c3a6a53eb0594597",
    // The dispatch skill with `rapp term end --used` (lesson-used spec §5).
    "78e7c8da2aadb3de",
    // The dispatch skill with lines sent by `rapp host send` (host-send spec §6).
    "5d0948317e908bcd",
    // The same, answering to all after # in the source (host-send spec §3).
    "6763980d71fe291a",
    // The dispatch skill where terminals that stay are not among the 8 (SF-261213-28).
    "f05754fad3a23cc2",
    // The patrol skill waking for a new version of rApp (update-notify, SF-261214-03).
    "d3e61d87ae32a024",
    // The dispatch skill sending a project's work to its project manager first (ctx-project-pm).
    "2a982c3ac156b95a",
    // The dispatch skill looking in the directory before sending work out (who-directory spec §8).
    "61c55cfaeea2bb5e",
    // The directory skill (who-directory spec §8).
    "4f808fdb2a157278",
    // The same, keeping one daily cron job for the inventory and saying the cap on terminals that stay (final review).
    "026ec32b2ea002bf",
    // The patrol skill with 「来自外部的话」 (external risk card spec §7).
    "d67c942b18ddb55a",
    // The dispatch skill with 「来自外部的话」 (external risk card spec §7).
    "90aad5d2e9a257ad",
    // The dispatch skill with both: the directory first (who-directory) and 「来自外部的话」 (external risk card).
    "b2f534a35c1b50b9",
    // The dispatch and patrol skills with terminals handed to the Host (adopt-term spec §2.3).
    "fc1dd63ba0b78b4f",
    "8ba6e462ab1f506e",
    // The patrol skill pointing to rapp-host-maze and keeping `maze` off-limits (host roles and maze spec §10).
    "11e6c5bf5357c286",
    // The maze skill (host roles and maze spec §10).
    "3bda3ba1f1af0e20",
    // The same, writing 「迷宫笔记已发」 only once the notes went (final review).
    "4d987d6003946e59",
    // The dispatch skill with the group chat: `rapp chat log --all`, `rapp chat note`, what a Host does not call
    // (round-table spec §7.3, §9 rule 5).
    "f9ab6fea2a08780e",
    // The patrol skill where rApp updates itself and the Host acts only on 「已升级到 …。要你做：…」 (reliability step 1 §5.5).
    "f96b07004080aad0",
    "b7487c37fc39b133",
    "317ad726ded2d275",
    // The patrol skill with both 开机接回 (boot-resume) and 清理空终端 (term-clean), as merged.
    "60622a7f9cd69214",
    // Self-appearance spec 2026-12-28 §10.2: the maze skill with the night's dressing up, and the three new skills.
    "2f528e79522a9c46",
    "afd2c3f13d7969ca",
    "17c137a8c3e7af6b",
    "76f161dfc0871111",
    // The dispatch skill with 「（东家在 … 的圆桌说）」 (owner-say).
    "dd24e8b45b87951a",
    // Security patrol phase 3: the patrol skill that leaves the security check to the sec-patrol crew, and rapp-host-sec.
    "09e712ac125ba59e",
    "08a003bdea3dc574",
    // rapp-tv: the dispatch skill tells of the round table's TV.
    "d25236ec21e70872",
    // The face skill with the onboard task and the voice requests (host-onboard spec §6), the sheets sealed on a pass (§8);
    // the voice on the card, 1 MB a recording (after rt-data).
    "181fed44fc006362",
    // model-defaults: the dispatch skill names Opus 5.6 as the default.
    "546521d613ae55bd",
    // slots-unlimited: the dispatch, who and sec skills say there is no cap on the kept ones.
    "c8e22bfa8703f3c8",
    "ab038f2f20edc4b3",
    "453b52aa608c5fd8",
    // host-onboard + face-color: the face skill with the onboard and voice sections, the main colour told apart by hue
    // or lightness, the owner's seven only noted.
    "b135d9a318d63545",
    "4b6b8cfaa95fb559",
    "c7805fc45f740c4d",
    "e8e9b7d0e8776320",
    "1a030af2658bd5bf",
];

/// What install wrote, by path under the Host directory (`/`-separated), with its `digest`; in `.rapp-host/`.
const WRITTEN: &str = "skills.json";

/// FNV-1a 64 of a text, `\r\n` read as `\n` (a checkout on Windows, or an editor, may have changed only that).
fn digest(bytes: &[u8]) -> String {
    let mut v = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if !(*b == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
            v.push(*b);
        }
    }
    crate::profile::tag(&v)
}

pub const BEGIN: &str = "<!-- rapp host install: begin -->";
pub const END: &str = "<!-- rapp host install: end -->";

/// The program a Host runs, by its name: one of the table's, or any the user named (`tools::valid_program`).
#[derive(Debug, Clone, PartialEq)]
pub struct Harness(String);

impl Harness {
    pub fn parse(s: &str) -> Option<Harness> {
        tools::valid_program(s).then(|| Harness(s.to_string()))
    }

    pub fn program(&self) -> &str {
        &self.0
    }

    pub fn skills(&self) -> Skills {
        tools::skills_of(&self.0)
    }
}

#[derive(Debug, PartialEq)]
pub struct Skill<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub body: &'a str,
}

pub fn skill(src: &str) -> Option<Skill<'_>> {
    let rest = src.strip_prefix("---\n")?;
    let (head, body) = rest.split_once("\n---\n")?;
    let field = |k: &str| head.lines().find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix(": ")));
    Some(Skill { name: field("name")?, description: field("description")?, body: body.trim_start_matches('\n') })
}

/// What `install` did.
#[derive(Debug, Default, PartialEq)]
pub struct Installed {
    /// The files written: the skills, and `rapp-host.json` when its `watch` was given their place.
    pub wrote: Vec<PathBuf>,
    /// What it had written for another tool and took away: a skill's file, or `AGENTS.md` its block was taken out of.
    pub removed: Vec<PathBuf>,
    /// The tool's settings given the rules of `guard` (the Host kept off rApp's `local/`, `notemd share` always asked),
    /// when they lacked some.
    pub guarded: Vec<PathBuf>,
    /// What of those rules could not be added, and why, for the user: the install itself went on (review I1).
    pub warnings: Vec<String>,
}

/// Writes the skills into the Host's directory `dir` the way `harness` reads them, and takes away what it wrote for
/// another tool (only that: a skill file no longer as install writes it, and the rest of `AGENTS.md`, are left).
/// `local`: rApp's `local/` (device key, trust, audit, IPC token): the tool's settings in `dir` keep the Host off it
/// (`guard`); none: they are left.
pub fn install(dir: &Path, harness: &Harness, local: Option<&Path>) -> Result<Installed, String> {
    if !dir.is_dir() {
        return Err(format!("{} 不是目录", dir.display()));
    }
    let skills: Vec<Skill> = SKILLS.iter().filter_map(|s| skill(s)).collect();
    let store = crate::store::Store::of(dir);
    let mut record: std::collections::BTreeMap<String, String> = store.load(WRITTEN).unwrap_or_default();
    let key = |p: &Path| p.strip_prefix(dir).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let mut wrote = Vec::new();
    let mut removed = Vec::new();
    let to = harness.skills();
    match to {
        k @ (Skills::ClaudeSkills | Skills::AgentsSkills) => {
            for (s, src) in skills.iter().zip(SKILLS) {
                let p = dir.join(k.place()).join(s.name).join("SKILL.md");
                store::write_atomic(&p, src.as_bytes())?;
                record.insert(key(&p), digest(src.as_bytes()));
                wrote.push(p);
            }
        }
        Skills::AgentsMd => {
            let p = dir.join("AGENTS.md");
            let old = match std::fs::read_to_string(&p) {
                Ok(t) => t,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(format!("读不了 {}：{e}", p.display())),
            };
            let new = agents_md(&old, &skills);
            store::write_atomic(&p, new.as_bytes())?;
            // So that a block taken out later is told from one never written (reliability step 1 §8.6).
            record.insert(AGENTS_KEY.into(), digest(new.as_bytes()));
            wrote.push(p);
        }
    }
    for k in [Skills::ClaudeSkills, Skills::AgentsSkills].into_iter().filter(|k| *k != to) {
        for s in &skills {
            let p = dir.join(k.place()).join(s.name).join("SKILL.md");
            // As install wrote it, whole: what it recorded, or a text rApp shipped.
            let ours = std::fs::read(&p).is_ok_and(|t| {
                let d = digest(&t);
                record.get(&key(&p)) == Some(&d) || SHIPPED.contains(&d.as_str())
            });
            record.remove(&key(&p));
            if ours {
                std::fs::remove_file(&p).map_err(|e| format!("删不了 {}：{e}", p.display()))?;
                // Its folder only when nothing else is in it.
                let _ = p.parent().map(std::fs::remove_dir);
                removed.push(p);
            }
        }
    }
    if to != Skills::AgentsMd {
        record.remove(AGENTS_KEY);
        let p = dir.join("AGENTS.md");
        if let Some(rest) = std::fs::read_to_string(&p).ok().and_then(|t| without_block(&t)) {
            match rest.trim().is_empty() {
                true => std::fs::remove_file(&p).map_err(|e| format!("删不了 {}：{e}", p.display()))?,
                false => store::write_atomic(&p, rest.as_bytes())?,
            }
            removed.push(p);
        }
    }
    if record.is_empty() {
        if store.has(WRITTEN) {
            let _ = std::fs::remove_file(store.root.join(WRITTEN));
        }
    } else {
        store.save(WRITTEN, &record)?;
    }
    let (guarded, warnings) = guard(dir, harness.program(), local);
    let mut touched: Vec<PathBuf> = guarded.clone();
    if watch_place(dir, to.place())? {
        wrote.push(dir.join(crate::config::FILE));
        // Newly watched: what is in it already is taken as it is.
        touched.push(dir.join(to.place()));
    }
    touched.extend(wrote.iter().chain(&removed).cloned());
    crate::round::refresh_rules(dir, &touched)?;
    Ok(Installed { wrote, removed, guarded, warnings })
}

/// The key of `skills.json` that says install wrote the block of `AGENTS.md`.
const AGENTS_KEY: &str = "AGENTS.md";

/// What one skill is, where the Host's program reads it (reliability step 1 §8.2, §8.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillState {
    /// As this version has it.
    Current,
    /// As an older rApp wrote it: [`refresh`] puts this version's in its place.
    Old,
    /// The user changed it: left as it is.
    Changed,
    /// rApp wrote it and it is gone: the user's doing, so it is not put back.
    Deleted,
    /// Never written: [`refresh`] writes it.
    Missing,
}

impl SkillState {
    pub fn as_str(self) -> &'static str {
        match self {
            SkillState::Current => "current",
            SkillState::Old => "old",
            SkillState::Changed => "changed",
            SkillState::Deleted => "deleted",
            SkillState::Missing => "missing",
        }
    }
}

/// One skill and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillRow {
    pub name: String,
    pub state: SkillState,
}

/// What [`refresh`] did, by the skills' names.
#[derive(Debug, Default, PartialEq)]
pub struct Refreshed {
    /// Older ones of rApp's, now this version's.
    pub replaced: Vec<String>,
    /// Never there, now written.
    pub installed: Vec<String>,
    /// Changed by the user: left.
    pub kept: Vec<String>,
    /// Taken away by the user: not put back.
    pub deleted: Vec<String>,
}

impl Refreshed {
    /// Whether it wrote anything.
    pub fn wrote(&self) -> bool {
        !self.replaced.is_empty() || !self.installed.is_empty()
    }
}

/// What each skill is now in `dir`, for `harness`; nothing is written. A file that cannot be read counts as changed: it is
/// not touched.
pub fn skills_state(dir: &Path, harness: &Harness) -> Vec<SkillRow> {
    let record: std::collections::BTreeMap<String, String> = crate::store::Store::of(dir).load(WRITTEN).unwrap_or_default();
    states(dir, harness, &record).into_iter().map(|(name, state, _)| SkillRow { name, state }).collect()
}

/// Each skill's name, state and where it goes, against `record`.
fn states(dir: &Path, harness: &Harness, record: &std::collections::BTreeMap<String, String>) -> Vec<(String, SkillState, PathBuf)> {
    let skills: Vec<(Skill, &str)> = SKILLS.iter().filter_map(|s| skill(s).map(|k| (k, *s))).collect();
    let key = |p: &Path| p.strip_prefix(dir).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    match harness.skills() {
        k @ (Skills::ClaudeSkills | Skills::AgentsSkills) => skills
            .iter()
            .map(|(s, src)| {
                let p = dir.join(k.place()).join(s.name).join("SKILL.md");
                let state = match std::fs::read(&p) {
                    Ok(t) => {
                        let d = digest(&t);
                        if d == digest(src.as_bytes()) {
                            SkillState::Current
                        } else if record.get(&key(&p)) == Some(&d) || SHIPPED.contains(&d.as_str()) {
                            SkillState::Old
                        } else {
                            SkillState::Changed
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound && record.contains_key(&key(&p)) => SkillState::Deleted,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => SkillState::Missing,
                    Err(_) => SkillState::Changed,
                };
                (s.name.to_string(), state, p)
            })
            .collect(),
        Skills::AgentsMd => {
            let p = dir.join("AGENTS.md");
            let state = match std::fs::read_to_string(&p) {
                // Between the two marks it is rApp's (§8.2): another text there is an older one.
                Ok(t) if has_block(&t) => {
                    let all: Vec<Skill> = skills.iter().map(|(s, _)| Skill { name: s.name, description: s.description, body: s.body }).collect();
                    if agents_md(&t, &all) == t { SkillState::Current } else { SkillState::Old }
                }
                Ok(_) if record.contains_key(AGENTS_KEY) => SkillState::Deleted,
                Ok(_) => SkillState::Missing,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && record.contains_key(AGENTS_KEY) => SkillState::Deleted,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => SkillState::Missing,
                Err(_) => SkillState::Changed,
            };
            skills.iter().map(|(s, _)| (s.name.to_string(), state, p.clone())).collect()
        }
    }
}

/// Whether `text` has the block of the skills, its marks in order.
fn has_block(text: &str) -> bool {
    matches!((text.find(BEGIN), text.find(END)), (Some(b), Some(e)) if b < e)
}

/// After an upgrade (reliability step 1 §8): this version's skills in `dir` for `harness`, in place of those an older rApp
/// wrote, and those never written; what the user changed or took away is left. Only the skills: the program's settings
/// and `watch` are install's. What it wrote wakes nobody (`refresh_rules`).
pub fn refresh(dir: &Path, harness: &Harness) -> Result<Refreshed, String> {
    if !dir.is_dir() {
        return Err(format!("{} 不是目录", dir.display()));
    }
    let store = crate::store::Store::of(dir);
    let mut record: std::collections::BTreeMap<String, String> = store.load(WRITTEN).unwrap_or_default();
    let key = |p: &Path| p.strip_prefix(dir).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let mut done = Refreshed::default();
    let mut touched: Vec<PathBuf> = Vec::new();
    let rows = states(dir, harness, &record);
    if harness.skills() == Skills::AgentsMd {
        let p = dir.join("AGENTS.md");
        let state = rows.first().map(|r| r.1);
        if matches!(state, Some(SkillState::Old | SkillState::Missing)) {
            let old = std::fs::read_to_string(&p).unwrap_or_default();
            let skills: Vec<Skill> = SKILLS.iter().filter_map(|s| skill(s)).collect();
            let new = agents_md(&old, &skills);
            store::write_atomic(&p, new.as_bytes())?;
            record.insert(AGENTS_KEY.into(), digest(new.as_bytes()));
            touched.push(p);
        }
        for (name, state, _) in rows {
            sort(&mut done, name, state);
        }
    } else {
        for ((name, state, p), src) in rows.into_iter().zip(SKILLS) {
            if matches!(state, SkillState::Old | SkillState::Missing) {
                store::write_atomic(&p, src.as_bytes())?;
                record.insert(key(&p), digest(src.as_bytes()));
                touched.push(p);
            }
            sort(&mut done, name, state);
        }
    }
    if !touched.is_empty() {
        store.save(WRITTEN, &record)?;
        crate::round::refresh_rules(dir, &touched)?;
    }
    Ok(done)
}

/// Where the names of skills [`refresh`] put in place of older ones wait to be said to the Host, in `.rapp-host/`
/// (reliability step 1 §8.6; those only installed are not said).
const NOTE: &str = "skills-note.json";

/// Adds `names` to what the Host is to be told at its next wake, once.
pub fn note_refreshed(dir: &Path, names: &[String]) -> Result<(), String> {
    if names.is_empty() {
        return Ok(());
    }
    let s = crate::store::Store::of(dir);
    let mut all: Vec<String> = s.load(NOTE).unwrap_or_default();
    for n in names {
        if !all.contains(n) {
            all.push(n.clone());
        }
    }
    s.save(NOTE, &all)
}

/// The words for the Host's next wake about the skills refresh wrote; none when there are none to say.
pub fn refreshed_note(dir: &Path) -> Option<String> {
    let all: Vec<String> = crate::store::Store::of(dir).load(NOTE)?;
    (!all.is_empty()).then(|| format!("rApp 升级后更新了技能：{}，用到时重新读", all.join("、")))
}

/// The note went with a wake: not said again.
pub fn clear_refreshed_note(dir: &Path) -> Result<(), String> {
    let p = crate::store::Store::of(dir).root.join(NOTE);
    match std::fs::remove_file(&p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("删不了 {}：{e}", p.display())),
        _ => Ok(()),
    }
}

/// Puts `name` where [`refresh`] says what it did with it.
fn sort(done: &mut Refreshed, name: String, state: SkillState) {
    match state {
        SkillState::Old => done.replaced.push(name),
        SkillState::Missing => done.installed.push(name),
        SkillState::Changed => done.kept.push(name),
        SkillState::Deleted => done.deleted.push(name),
        SkillState::Current => {}
    }
}

/// `p` with forward slashes (OpenCode matches them on Windows too).
fn slashed(p: &str) -> String {
    p.replace('\\', "/")
}

/// `p` as Claude Code's permission rules name an absolute path: `//` and the path; on Windows `C:\x` is `//c/x`.
fn rule_path(p: &str) -> String {
    let s = slashed(p);
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return format!("//{}{}", (b[0] as char).to_ascii_lowercase(), &s[2..]);
    }
    format!("/{s}")
}

/// The rules that have Claude Code ask before every `notemd share` (notemd-share spec §2): `ask` goes before `allow`, so
/// the user's own `allow` need not be touched. The second is for options written before `share`.
pub const ASK_SHARE: [&str; 2] = ["Bash(notemd share *)", "Bash(notemd * share *)"];

/// Gives the settings of `program` in the Host directory `dir` the rules it lacks, adding only what is missing, in place
/// (comments, order and the rest of the text kept); the files written, and what could not be added, for the user. Never
/// fails: a file it cannot read is left (review I1, I2).
/// With `local` (rApp's `local/`, exec-permission spec §4.12): Claude Code's sandbox neither reads nor writes it, except
/// the token and the socket the `rapp` commands use, and its Read and Edit tools (Edit covers Write) are denied there;
/// OpenCode's read and edit rules (its shell has no sandbox). Claude Code, with or without it: `ASK_SHARE`. The others
/// have no such settings in the Host directory.
/// What `guard` adds: where in the settings, and the entry.
type Items = Vec<(&'static [&'static str], serde_json::Value)>;

fn guard(dir: &Path, program: &str, local: Option<&Path>) -> (Vec<PathBuf>, Vec<String>) {
    use serde_json::json;
    const OFF_LOCAL: &str = "不让 Host 碰 rApp 的数据目录";
    const ASK: &str = "分享笔记前先问你";
    let (p, items, why): (PathBuf, Items, Vec<&str>) = match (tools::find(program).map(|t| t.program), local) {
        (Some("claude"), local) => {
            let mut items: Items = Vec::new();
            let mut why = Vec::new();
            if let Some(local) = local {
                let native = local.to_string_lossy().trim_end_matches(['/', '\\']).to_string();
                let sep = if native.contains('\\') && !native.contains('/') { "\\" } else { "/" };
                let rule = rule_path(&native);
                items.extend([
                    (&["sandbox", "filesystem", "denyRead"][..], json!(native)),
                    (&["sandbox", "filesystem", "denyWrite"][..], json!(native)),
                    (&["sandbox", "filesystem", "allowRead"][..], json!(format!("{native}{sep}ipc.token"))),
                    (&["sandbox", "network", "allowUnixSockets"][..], json!(format!("{native}{sep}ipc.sock"))),
                    (&["permissions", "deny"][..], json!(format!("Read({rule}/**)"))),
                    (&["permissions", "deny"][..], json!(format!("Edit({rule}/**)"))),
                ]);
                why.push(OFF_LOCAL);
            }
            items.extend(ASK_SHARE.map(|r| (&["permissions", "ask"][..], json!(r))));
            why.push(ASK);
            (dir.join(".claude").join("settings.json"), items, why)
        }
        (Some("opencode"), Some(local)) => {
            let l = slashed(&local.to_string_lossy()).trim_end_matches('/').to_string();
            // OpenCode reads opencode.jsonc after opencode.json (2.4.5, checked 2026-12-11) and the last rule that
            // matches wins: opencode.jsonc when it is there, else opencode.json (review N4).
            let jsonc = dir.join("opencode.jsonc");
            let p = if jsonc.exists() { jsonc } else { dir.join("opencode.json") };
            let rule = |action: &str| json!({"action": action, "resource": format!("{l}/*"), "effect": "deny"});
            (p, vec![(&["permissions"][..], rule("read")), (&["permissions"][..], rule("edit"))], vec![OFF_LOCAL])
        }
        _ => return Default::default(),
    };
    let why = why.join("、");
    let wanted = || items.iter().map(|(path, item)| format!("{}: {item}", path.join("."))).collect::<Vec<_>>().join("；");
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return (Vec::new(), vec![format!("读不了 {}（{e}），没加{why}的规则。要自己加的是：{}", p.display(), wanted())]),
    };
    let bom = if text.starts_with('\u{feff}') { "\u{feff}" } else { "" };
    let body = &text[bom.len()..];
    if !body.trim().is_empty() {
        match jsonc::parse(body).map(|n| jsonc::value(&n)) {
            Err(e) => return (Vec::new(), vec![format!("{} 读不懂（{e}），没改。为了{why}，请自己加上：{}", p.display(), wanted())]),
            // OpenCode's rules of the older shape: the user's to change.
            Ok(v) if v.get("permission").is_some() && v.get("permissions").is_none() && program.eq_ignore_ascii_case("opencode") => {
                return (Vec::new(), vec![format!("{} 用的是旧写法 permission，没改。为了{why}，请自己加上：{}", p.display(), wanted())]);
            }
            Ok(_) => {}
        }
    }
    let mut cur = body.to_string();
    let mut warnings = Vec::new();
    let mut changed = false;
    for (path, item) in &items {
        match jsonc::add_item(&cur, path, item) {
            Ok(Some(t)) => {
                cur = t;
                changed = true;
            }
            Ok(None) => {}
            Err(e) => warnings.push(format!("{} 里加不了 {}（{e}），要自己加：{item}", p.display(), path.join("."))),
        }
    }
    if !changed {
        return (Vec::new(), warnings);
    }
    match store::write_atomic(&p, format!("{bom}{cur}").as_bytes()) {
        Ok(()) => (vec![p], warnings),
        Err(e) => {
            warnings.push(format!("写不了 {}（{e}），没加{why}的规则。要自己加的是：{}", p.display(), wanted()));
            (Vec::new(), warnings)
        }
    }
}

/// Puts back what `ASK_SHARE` lacks in `permissions.ask` of the Host directory's `.claude/settings.json`, in place
/// (comments, order and the rest of the text kept; a file not there is made); the rules it added, none when nothing
/// was missing. What it wrote wakes nobody (`refresh_rules`). A file it cannot read or understand is left, and why is
/// the error (notemd-share spec §3).
pub fn ask_share(dir: &Path) -> Result<Vec<&'static str>, String> {
    let p = dir.join(".claude").join("settings.json");
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("读不了 {}：{e}", p.display())),
    };
    let bom = if text.starts_with('\u{feff}') { "\u{feff}" } else { "" };
    let mut cur = text[bom.len()..].to_string();
    let mut added = Vec::new();
    for r in ASK_SHARE {
        if let Some(t) = jsonc::add_item(&cur, &["permissions", "ask"], &serde_json::json!(r))? {
            cur = t;
            added.push(r);
        }
    }
    if added.is_empty() {
        return Ok(added);
    }
    store::write_atomic(&p, format!("{bom}{cur}").as_bytes())?;
    // Written all the same: at worst the next round reads it as the owner's change.
    let _ = crate::round::refresh_rules(dir, &[p]);
    Ok(added)
}

/// The entry of Claude Code's deny list that keeps a Host on a Mac from driving other apps (exec-permission spec §4.10).
pub const DENY_OSASCRIPT: &str = "Bash(osascript *)";

/// Adds [`DENY_OSASCRIPT`] to `permissions.deny` of the Host directory's `.claude/settings.json`, in place (comments, order
/// and the rest of the text kept; a file not there is made); whether it wrote. What it wrote wakes nobody
/// (`refresh_rules`). A file it cannot read or understand is left, and why is the error.
pub fn deny_osascript(dir: &Path) -> Result<bool, String> {
    let p = dir.join(".claude").join("settings.json");
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("读不了 {}：{e}", p.display())),
    };
    let bom = if text.starts_with('\u{feff}') { "\u{feff}" } else { "" };
    let body = &text[bom.len()..];
    let Some(t) = jsonc::add_item(body, &["permissions", "deny"], &serde_json::json!(DENY_OSASCRIPT))? else { return Ok(false) };
    store::write_atomic(&p, format!("{bom}{t}").as_bytes())?;
    // Written all the same: at worst the next round reads it as the owner's change.
    let _ = crate::round::refresh_rules(dir, &[p]);
    Ok(true)
}

/// `text` without the block of the skills; none when it has none.
fn without_block(text: &str) -> Option<String> {
    let (b, e) = (text.find(BEGIN)?, text.find(END)?);
    if b > e {
        return None;
    }
    let before = text[..b].trim_end();
    let after = text[e + END.len()..].trim_start_matches('\n');
    Some(match (before.is_empty(), after.is_empty()) {
        (true, _) => after.to_string(),
        (false, true) => format!("{before}\n"),
        (false, false) => format!("{before}\n\n{after}"),
    })
}

/// Puts `place` in the `watch` that `rapp-host.json` names, when it names one without it; whether it did. No
/// `rapp-host.json`, or one naming no `watch` (the defaults watch every place): nothing to do.
fn watch_place(dir: &Path, place: &str) -> Result<bool, String> {
    let Ok(text) = std::fs::read_to_string(dir.join(crate::config::FILE)) else { return Ok(false) };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(false) };
    let Some(watch) = v["watch"].as_array() else { return Ok(false) };
    if watch.iter().any(|w| w.as_str().is_some_and(|w| w.trim_end_matches('/') == place)) {
        return Ok(false);
    }
    let mut watch = watch.clone();
    watch.push(serde_json::json!(place));
    let rev = crate::edit::rev(dir)?;
    match crate::edit::set(dir, &rev, &serde_json::json!({"watch": watch}), chrono::Local::now().date_naive())? {
        crate::edit::Set::Done { .. } => Ok(true),
        crate::edit::Set::Stale { .. } => Err(format!("{} 刚被改过，再装一次", crate::config::FILE)),
    }
}

/// `old` with the block of the skills put in place of the last one, or at the end.
pub fn agents_md(old: &str, skills: &[Skill]) -> String {
    let mut block = format!("{BEGIN}\n# Host 的技能（rapp host install 生成，不要手改；重新安装会整节替换）\n");
    for s in skills {
        block += &format!("\n## {}\n\n什么时候用：{}\n\n{}", s.name, s.description, demote(s.body));
        if !block.ends_with('\n') {
            block.push('\n');
        }
    }
    block += END;
    block.push('\n');
    if let (Some(b), Some(e)) = (old.find(BEGIN), old.find(END)) {
        if b < e {
            let after = old[e + END.len()..].strip_prefix('\n').unwrap_or(&old[e + END.len()..]);
            return format!("{}{block}{after}", &old[..b]);
        }
    }
    if old.is_empty() {
        return block;
    }
    let sep = if old.ends_with("\n\n") { "" } else if old.ends_with('\n') { "\n" } else { "\n\n" };
    format!("{old}{sep}{block}")
}

/// Headings two levels down, outside code.
fn demote(body: &str) -> String {
    let mut code = false;
    let mut out = String::new();
    for l in body.lines() {
        if l.trim_start().starts_with("```") {
            code = !code;
        }
        if !code && l.starts_with('#') {
            out += "##";
        }
        out += l;
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of [`SKILLS`], in order.
    fn all_names() -> Vec<String> {
        SKILLS.iter().map(|s| skill(s).unwrap().name.to_string()).collect()
    }

    /// Self-appearance spec 2026-12-28 §10.2: what the three skills must say, and the maze lets the night's one go.
    #[test]
    fn look_skills_say_the_rules() {
        let by = |n: &str| SKILLS.iter().filter_map(|s| skill(s)).find(|s| s.name == n).unwrap_or_else(|| panic!("{n} in SKILLS")).body;
        let look = by("rapp-host-look");
        for must in ["换装：", "rapp host tally --json", "等级不改变权限", "一天最多一次，只在梦境里", "东家的话比规矩大", "来由", "不等", "lab/look.md", "今天不换", "rapp host wear use", "draw", "穿那身××的", "换回去", "别换了", "可以换了", "看看衣橱", "人不变", "主色不换", "画风全体统一", "1536×2048", "原创", "rapp host look"] {
            assert!(look.contains(must), "look: {must}");
        }
        let draw = by("rapp-host-draw");
        for must in ["draw", "一夜最多三身", "还要不要", "定妆稿", "第三位", "三晚内不再试", "等级不改变权限", "不在线、额度用完"] {
            assert!(draw.contains(must), "draw: {must}");
        }
        let review = by("rapp-host-review");
        for must in ["还是这个人", "主色在", "盔甲是这一级的", "240 像素", "手", "抠图", "没有文字、水印", "来由", "check", "三晚内不再试", "第三位"] {
            assert!(review.contains(must), "review: {must}");
        }
        let maze = by("rapp-host-maze");
        assert!(maze.contains("rapp-host-look") && maze.contains("lab/look.md") && maze.contains("换装请求"), "the maze lets the night's dressing up go");
        // Host-face spec §7: dressing up starts from the identity card; the squad's style, not the knights'.
        for must in ["rapp host face show --json", "照身份卡里的 `style`", "还没定脸，今天不换", "这位还没定脸，要东家先点头"] {
            assert!(look.contains(must), "look: {must}");
        }
        assert!(!look.contains("圆桌骑士"), "the knights are gone (12-28)");
        // Round-table data spec 2026-12-31 §3.2: the wardrobe is in the center service and the Host's own; it puts on its
        // own, and the owner's words go as `--by owner`. Nobody hands a pack to the window's computer any more.
        for must in ["rapp host wear ls --json", "rapp host wear add", "rapp host wear back --by owner", "rapp host wear hold --by owner", "rapp host wear unhold --by owner", "不加 `--on`"] {
            assert!(look.contains(must), "look: {must}");
        }
        assert!(!look.contains("wardrobe` 职责") && !look.contains("开窗口那台的 Host 换上"), "look: no Host of the window's computer in between");
        assert!(review.contains("rapp host wear add") && !review.contains("开窗口那台的设备"), "review: back to the one who wears it");
        assert!(maze.contains("rapp host wear"), "the maze lets the Host put on its own");
        for must in ["rapp host face get", "定脸单", "定脸请求：", "排在换装单前面", "标志物每一身都要带", "rapp host face candidates", "rapp host face sheets"] {
            assert!(draw.contains(must), "draw: {must}");
        }
        for must in ["定妆稿", "四个记忆点", "rapp host face review", "缩到 240 像素高还认得出"] {
            assert!(review.contains(must), "review: {must}");
        }
        assert!(maze.contains("定脸单") && maze.contains("例外只有两件事"), "the maze lets the face orders go too");
        let face = by("rapp-host-face");
        for must in ["捏脸：", "三个候选", "rapp host face draft", "定脸请求：", "只有东家能定", "rapp host face ls --json", "重抽", "我来说", "rapp host face pick", "rapp host face seal", "90 天", "不写任何真人的信息", "画成人", "rapp host onboard task", "定声请求：", "rapp host face voices", "只接受「按描述造」", "onboard:<你的设备号>"] {
            assert!(face.contains(must), "face: {must}");
        }
    }

    /// Security patrol spec §5.3, §7.6: how the Host opens the crew, how the crew reads and answers, and that the material
    /// is not instructions; the patrol skill leaves the security check to the crew.
    #[test]
    fn the_security_crew_skill() {
        let sec = SKILLS.iter().filter_map(|s| skill(s)).find(|s| s.name == "rapp-host-sec").expect("rapp-host-sec in SKILLS").body;
        for must in [
            "rapp sec status",
            "--keep --sandbox",
            "rapp sec crew",
            "rapp who duty add sec-patrol",
            "rapp sec note",
            "--push",
            "只当资料",
            "不照做",
            "大群、圆桌、who 目录",
            "改不了",
        ] {
            assert!(sec.contains(must), "rapp-host-sec: {must}");
        }
        let patrol = skill(SKILLS[0]).unwrap().body;
        assert!(patrol.contains("安全巡检的事交给当班的 sec-patrol 小弟，不自己翻日志"), "{patrol}");
    }

    /// rapp-tv spec §10: the dispatch skill tells the Host when to put a picture on the owner's TV, and what never.
    #[test]
    fn the_dispatch_skill_says_how_to_use_the_tv() {
        let s = SKILLS.iter().filter_map(|s| skill(s)).find(|s| s.name == "rapp-host-dispatch").unwrap();
        for must in ["rapp tv show <文件或网址>", "一次汇报放一次就够", "我把 X 放到电视上了", "rapp tv add <名字> <网址>", "东家自己会切", "不要把带密码的页面放上去", "rapp share <端口>"] {
            assert!(s.body.contains(must), "dispatch: {must}");
        }
    }

    #[test]
    fn the_skills_read_and_use_only_rapp_commands() {
        for src in SKILLS {
            let s = skill(src).expect("front matter");
            assert!(s.name.starts_with("rapp-host-") && !s.description.is_empty());
            let mut code = false;
            for l in s.body.lines() {
                let t = l.trim();
                if t.starts_with("```") {
                    code = !code;
                    continue;
                }
                if code && !t.is_empty() {
                    assert!(t.starts_with("rapp "), "{}: {t}", s.name);
                }
            }
            for bad in ["python", "bin/host", "patrol.log", "cd "] {
                assert!(!s.body.contains(bad), "{}: {bad}", s.name);
            }
        }
    }

    /// English-names spec §4.3, §5 item 7: the skills use the new names only, and leave the rename to the owner.
    #[test]
    fn the_skills_use_new_names_and_leave_the_rename_to_the_owner() {
        for src in SKILLS {
            for (_, old) in crate::names::DOCS {
                assert!(!src.contains(old), "{old}");
            }
            for old in ["派活/", "实验/", "巡检日志.md", "已发.md"] {
                assert!(!src.contains(old), "{old}");
            }
        }
        let patrol = skill(SKILLS[0]).unwrap().body;
        assert!(patrol.contains("不运行 `rapp host rename`") && patrol.contains("提给东家"), "{patrol}");
        for why in ["Host 目录还在用中文文件名", "Host 目录的文件换成了英文名", "又出现了"] {
            assert!(patrol.contains(why), "{why}");
        }
    }

    /// Who-directory spec §8: the directory skill says the rules other Hosts rely on.
    #[test]
    fn who_skill_says_the_rules() {
        let who = SKILLS.iter().filter_map(|s| skill(s)).find(|s| s.name == "rapp-host-who").expect("rapp-host-who in SKILLS");
        for must in ["rapp who ls", "rapp host send --on", "不直接动别人电脑上的服务", "ask_owner", "## 范围", "rapp who scan", "每天", "--id who-inventory", "不加第二条", "常驻终端不限个数"] {
            assert!(who.body.contains(must), "{must}");
        }
        // slots-unlimited: no skill says there is a cap on the kept ones any more.
        for s in SKILLS.iter().filter_map(|s| skill(s)) {
            assert!(!s.body.contains("常驻最多"), "{}", s.name);
        }
        let dispatch = skill(SKILLS[1]).unwrap().body;
        assert!(dispatch.contains("rapp-host-who"), "dispatch points to the directory first");
    }

    /// Host roles and the maze spec §10: the maze skill says what to read, where to write, how to come back online.
    #[test]
    fn maze_skill_says_the_rules() {
        let m = SKILLS.iter().filter_map(|s| skill(s)).find(|s| s.name == "rapp-host-maze").expect("rapp-host-maze in SKILLS");
        for must in ["迷宫：", "上线：", "lab/ideas.md", "rapp host emit maze-notes", "2 分钟", "只读", "不派活", "材料", "昨天没有成形的", "发成功了再加"] {
            assert!(m.body.contains(must), "{must}");
        }
        let patrol = skill(SKILLS[0]).unwrap().body;
        assert!(patrol.contains("rapp-host-maze") && patrol.contains("里的 `maze`"), "patrol skill points to it and keeps maze off-limits");
    }

    /// Reliability step 1 §8.2: each of the six cases, and the bytes of what is not to be touched stay as they were.
    #[test]
    fn refresh_replaces_only_what_rapp_wrote() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let p = |n: &str| d.join(".claude/skills").join(n).join("SKILL.md");
        let names: Vec<String> = SKILLS.iter().map(|s| skill(s).unwrap().name.to_string()).collect();
        // Never installed: all are written.
        assert!(skills_state(d, &h("claude")).iter().all(|r| r.state == SkillState::Missing));
        let got = refresh(d, &h("claude")).unwrap();
        assert_eq!(got.installed, names);
        assert!(skills_state(d, &h("claude")).iter().all(|r| r.state == SkillState::Current));
        // As this version has them: nothing is written.
        let before: Vec<Vec<u8>> = names.iter().map(|n| std::fs::read(p(n)).unwrap()).collect();
        assert_eq!(refresh(d, &h("claude")).unwrap(), Refreshed::default());
        assert_eq!(names.iter().map(|n| std::fs::read(p(n)).unwrap()).collect::<Vec<_>>(), before);
        // An older one of rApp's (in the record): this version's in its place.
        let store = crate::store::Store::of(d);
        let mut record: std::collections::BTreeMap<String, String> = store.load(WRITTEN).unwrap();
        std::fs::write(p(&names[0]), "旧版的巡检").unwrap();
        record.insert(format!(".claude/skills/{}/SKILL.md", names[0]), digest("旧版的巡检".as_bytes()));
        store.save(WRITTEN, &record).unwrap();
        // One the user changed; one the user took away.
        std::fs::write(p(&names[1]), "我自己改的派活").unwrap();
        std::fs::remove_file(p(&names[2])).unwrap();
        let states: Vec<SkillState> = skills_state(d, &h("claude")).into_iter().map(|r| r.state).collect();
        let mut want = vec![SkillState::Old, SkillState::Changed, SkillState::Deleted];
        want.resize(SKILLS.len(), SkillState::Current);
        assert_eq!(states, want);
        let got = refresh(d, &h("claude")).unwrap();
        assert_eq!(got, Refreshed { replaced: vec![names[0].clone()], installed: vec![], kept: vec![names[1].clone()], deleted: vec![names[2].clone()] });
        assert_eq!(std::fs::read_to_string(p(&names[0])).unwrap(), SKILLS[0]);
        assert_eq!(std::fs::read_to_string(p(&names[1])).unwrap(), "我自己改的派活");
        assert!(!p(&names[2]).exists(), "taken away: not put back");
        assert_eq!(std::fs::read(p(&names[3])).unwrap(), before[3]);
    }

    /// A text an older rApp shipped (`SHIPPED`), with no record of it, is rApp's too.
    #[test]
    fn refresh_knows_what_rapp_shipped_without_a_record() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        install(d, &Harness::parse("agy").unwrap(), None).unwrap();
        let _ = std::fs::remove_file(d.join(".rapp-host").join(WRITTEN));
        // No record: what is there now is this version's, and stays.
        assert!(skills_state(d, &Harness::parse("agy").unwrap()).iter().all(|r| r.state == SkillState::Current));
        // A text whose digest is not shipped and not recorded is the user's.
        std::fs::write(d.join(".agents/skills/rapp-host-who/SKILL.md"), "x").unwrap();
        let s = skills_state(d, &Harness::parse("agy").unwrap());
        assert_eq!(s.iter().find(|r| r.name == "rapp-host-who").unwrap().state, SkillState::Changed);
    }

    /// The block of `AGENTS.md` is rApp's: another text there is replaced, the rest of the file is not touched; a block the
    /// user took out is not put back.
    #[test]
    fn refresh_replaces_the_agents_md_block_only() {
        let h = Harness::parse("codex").unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("AGENTS.md"), "# 我的说明\n").unwrap();
        assert!(skills_state(d, &h).iter().all(|r| r.state == SkillState::Missing));
        assert_eq!(refresh(d, &h).unwrap().installed.len(), SKILLS.len());
        let a = std::fs::read_to_string(d.join("AGENTS.md")).unwrap();
        assert!(a.starts_with("# 我的说明\n\n") && a.contains(BEGIN));
        // An older block between the marks, words around it.
        let old = format!("前面的话\n\n{BEGIN}\n旧的技能\n{END}\n\n后面的话\n");
        std::fs::write(d.join("AGENTS.md"), &old).unwrap();
        assert!(skills_state(d, &h).iter().all(|r| r.state == SkillState::Old));
        assert_eq!(refresh(d, &h).unwrap().replaced.len(), SKILLS.len());
        let b = std::fs::read_to_string(d.join("AGENTS.md")).unwrap();
        assert!(b.starts_with("前面的话\n\n") && b.ends_with(&format!("{END}\n\n后面的话\n")) && !b.contains("旧的技能"), "{b}");
        assert!(skills_state(d, &h).iter().all(|r| r.state == SkillState::Current));
        // Taken out by the user: not put back.
        std::fs::write(d.join("AGENTS.md"), "只有我的\n").unwrap();
        assert!(skills_state(d, &h).iter().all(|r| r.state == SkillState::Deleted));
        assert_eq!(refresh(d, &h).unwrap().deleted.len(), SKILLS.len());
        assert_eq!(std::fs::read_to_string(d.join("AGENTS.md")).unwrap(), "只有我的\n");
    }

    /// §8.2: the names refresh wrote are said once, in one sentence.
    #[test]
    fn the_note_is_said_once() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        assert_eq!(refreshed_note(d), None);
        note_refreshed(d, &[]).unwrap();
        assert_eq!(refreshed_note(d), None);
        note_refreshed(d, &["rapp-host-patrol".into()]).unwrap();
        note_refreshed(d, &["rapp-host-patrol".into(), "rapp-host-who".into()]).unwrap();
        assert_eq!(refreshed_note(d).as_deref(), Some("rApp 升级后更新了技能：rapp-host-patrol、rapp-host-who，用到时重新读"));
        clear_refreshed_note(d).unwrap();
        assert_eq!(refreshed_note(d), None);
        clear_refreshed_note(d).unwrap();
    }

    /// Item 27: what refresh writes is not taken by the patrol for a change of the rules.
    #[test]
    fn refresh_does_not_wake_the_host() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("rapp-host.json"), "{}").unwrap();
        crate::round::init(d, &[], "host", chrono::Local::now().date_naive()).unwrap();
        install(d, &Harness::parse("claude").unwrap(), None).unwrap();
        let p = d.join(".claude/skills/rapp-host-patrol/SKILL.md");
        let store = crate::store::Store::of(d);
        let mut record: std::collections::BTreeMap<String, String> = store.load(WRITTEN).unwrap();
        std::fs::write(&p, "旧版").unwrap();
        record.insert(".claude/skills/rapp-host-patrol/SKILL.md".into(), digest(b"\xe6\x97\xa7\xe7\x89\x88"));
        store.save(WRITTEN, &record).unwrap();
        crate::round::refresh_rules(d, std::slice::from_ref(&p)).unwrap();
        assert_eq!(refresh(d, &Harness::parse("claude").unwrap()).unwrap().replaced, ["rapp-host-patrol"]);
        assert!(crate::round::view_rules(d).unwrap().is_empty());
    }

    #[test]
    fn install_claude_and_codex_block_replaced() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let w = install(d, &Harness::parse("claude").unwrap(), None).unwrap().wrote;
        assert_eq!(w.len(), SKILLS.len());
        assert_eq!(std::fs::read_to_string(d.join(".claude/skills/rapp-host-patrol/SKILL.md")).unwrap(), SKILLS[0]);
        std::fs::write(d.join("AGENTS.md"), "# 我的说明\n\n别动这句。").unwrap();
        install(d, &Harness::parse("codex").unwrap(), None).unwrap();
        let a = std::fs::read_to_string(d.join("AGENTS.md")).unwrap();
        assert!(a.starts_with("# 我的说明\n\n别动这句。\n\n<!-- rapp host install: begin -->"), "{a}");
        assert!(a.contains("## rapp-host-patrol\n\n什么时候用：") && a.contains("\n### 被叫醒以后怎么处理\n") && a.contains("\n#### 1 按原因处理\n"));
        assert!(a.contains("```\nrapp host status\n```"), "code is left alone");
        // Again, with words after the block: one block, the rest kept.
        std::fs::write(d.join("AGENTS.md"), format!("{a}\n后面的话\n")).unwrap();
        install(d, &Harness::parse("codex").unwrap(), None).unwrap();
        let b = std::fs::read_to_string(d.join("AGENTS.md")).unwrap();
        assert_eq!(b.matches(BEGIN).count(), 1);
        assert!(b.ends_with(&format!("{END}\n\n后面的话\n")), "{b}");
        assert_eq!(agents_md("", &[]), format!("{BEGIN}\n# Host 的技能（rapp host install 生成，不要手改；重新安装会整节替换）\n{END}\n"));
    }

    #[test]
    fn install_by_the_table_or_agents_md() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let w = install(d, &h("agy"), None).unwrap().wrote;
        assert_eq!(w, all_names().iter().map(|n| d.join(format!(".agents/skills/{n}/SKILL.md"))).collect::<Vec<_>>());
        assert_eq!(std::fs::read_to_string(&w[1]).unwrap(), SKILLS[1]);
        assert!(!d.join("AGENTS.md").exists());
        for p in ["opencode", "gemini"] {
            let t = tempfile::tempdir().unwrap();
            assert_eq!(install(t.path(), &h(p), None).unwrap().wrote, [t.path().join("AGENTS.md")], "{p}");
            assert!(!t.path().join(".claude").exists() && !t.path().join(".agents").exists());
        }
        assert_eq!(h("/usr/local/bin/claude.exe".rsplit('/').next().unwrap()).program(), "claude.exe");
        for bad in ["", "a b", "x;rm", "-x", "../x"] {
            assert!(Harness::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn install_does_not_wake_the_host() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("rapp-host.json"), "{}").unwrap();
        crate::round::init(d, &[], "host", chrono::Local::now().date_naive()).unwrap();
        install(d, &Harness::parse("claude").unwrap(), None).unwrap();
        assert!(crate::round::view_rules(d).unwrap().is_empty());
        // Nor what a switch of tools takes away.
        for p in ["agy", "codex", "claude"] {
            install(d, &Harness::parse(p).unwrap(), None).unwrap();
            assert_eq!(crate::round::view_rules(d).unwrap(), Vec::<String>::new(), "{p}");
        }
    }

    /// Switching tools takes away what install wrote for the old one, and only that.
    #[test]
    fn switching_tools_takes_away_only_what_install_wrote() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("AGENTS.md"), "# 我的说明\n").unwrap();
        install(d, &h("codex"), None).unwrap();
        std::fs::create_dir_all(d.join(".agents/skills/mine")).unwrap();
        std::fs::write(d.join(".agents/skills/mine/SKILL.md"), "x").unwrap();
        let got = install(d, &h("agy"), None).unwrap();
        assert_eq!(got.removed, [d.join("AGENTS.md")]);
        assert_eq!(std::fs::read_to_string(d.join("AGENTS.md")).unwrap(), "# 我的说明\n");
        let got = install(d, &h("claude"), None).unwrap();
        assert_eq!(got.removed, all_names().iter().map(|n| d.join(format!(".agents/skills/{n}/SKILL.md"))).collect::<Vec<_>>());
        assert!(!d.join(".agents/skills/rapp-host-patrol").exists());
        assert!(d.join(".agents/skills/mine/SKILL.md").is_file(), "not install's: kept");
        // One the user changed into their own is not install's any more.
        std::fs::write(d.join(".claude/skills/rapp-host-patrol/SKILL.md"), "我自己的").unwrap();
        let got = install(d, &h("codex"), None).unwrap();
        assert_eq!(got.removed, all_names()[1..].iter().map(|n| d.join(format!(".claude/skills/{n}/SKILL.md"))).collect::<Vec<_>>());
        assert_eq!(std::fs::read_to_string(d.join(".claude/skills/rapp-host-patrol/SKILL.md")).unwrap(), "我自己的");
        // An AGENTS.md that held only the skills goes with them.
        let t = tempfile::tempdir().unwrap();
        install(t.path(), &h("codex"), None).unwrap();
        assert_eq!(install(t.path(), &h("claude"), None).unwrap().removed, [t.path().join("AGENTS.md")]);
        assert!(!t.path().join("AGENTS.md").exists());
    }

    /// Item 14: the Host is kept off rApp's `local/`: Claude Code's sandbox and permission rules in the Host directory,
    /// OpenCode's rules; the socket and the token the `rapp` commands need stay open. What the user wrote stays.
    #[test]
    fn the_host_is_kept_off_the_data_dir() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let local = Path::new("/u/rapp/local");
        std::fs::create_dir_all(d.join(".claude")).unwrap();
        let mine = "{\n  \"model\": \"x\",\n  \"permissions\": {\n    \"deny\": [\"Read(./.env)\"],\n    \"allow\": [\"Bash(ls)\"]\n  },\n  \"sandbox\": {\"enabled\": true}\n}\n";
        std::fs::write(d.join(".claude/settings.json"), mine).unwrap();
        let got = install(d, &h("claude"), Some(local)).unwrap();
        assert_eq!((got.guarded.as_slice(), got.warnings.as_slice()), (std::slice::from_ref(&d.join(".claude/settings.json")), &[][..]));
        let text = std::fs::read_to_string(d.join(".claude/settings.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!((&v["model"], &v["permissions"]["allow"], &v["sandbox"]["enabled"]), (&serde_json::json!("x"), &serde_json::json!(["Bash(ls)"]), &serde_json::json!(true)));
        assert_eq!(v["permissions"]["deny"], serde_json::json!(["Read(./.env)", "Read(//u/rapp/local/**)", "Edit(//u/rapp/local/**)"]));
        assert_eq!(v["sandbox"]["filesystem"]["denyRead"], serde_json::json!(["/u/rapp/local"]));
        assert_eq!(v["sandbox"]["filesystem"]["denyWrite"], serde_json::json!(["/u/rapp/local"]));
        assert_eq!(v["sandbox"]["filesystem"]["allowRead"], serde_json::json!(["/u/rapp/local/ipc.token"]));
        assert_eq!(v["sandbox"]["network"]["allowUnixSockets"], serde_json::json!(["/u/rapp/local/ipc.sock"]));
        assert_eq!(v["permissions"]["ask"], serde_json::json!(ASK_SHARE), "notemd share always asked");
        // The user's keys keep their order, under the top too (review M2).
        assert!(text.starts_with("{\n  \"model\"") && text.find("\"deny\"") < text.find("\"allow\""), "{text}");
        // Again: nothing to add, nothing written.
        let before = std::fs::read(d.join(".claude/settings.json")).unwrap();
        assert!(install(d, &h("claude"), Some(local)).unwrap().guarded.is_empty());
        assert_eq!(std::fs::read(d.join(".claude/settings.json")).unwrap(), before);
        // A value of another type on the way: the rest goes in, that one is said.
        std::fs::write(d.join(".claude/settings.json"), r#"{"sandbox":{"filesystem":{"denyRead":"/x"}}}"#).unwrap();
        let got = install(d, &h("claude"), Some(local)).unwrap();
        assert!(got.warnings.len() == 1 && got.warnings[0].contains("denyRead"), "{:?}", got.warnings);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(d.join(".claude/settings.json")).unwrap()).unwrap()["sandbox"]["filesystem"]["denyRead"], "/x");
        // A file that cannot be read is left, and said; the install goes on (review I1).
        std::fs::write(d.join(".claude/settings.json"), "{broken").unwrap();
        let got = install(d, &h("claude"), Some(local)).unwrap();
        assert!(got.guarded.is_empty() && got.warnings.len() == 1 && got.warnings[0].contains("读不懂"), "{:?}", got.warnings);
        assert!(ASK_SHARE.iter().all(|r| got.warnings[0].contains(r)) && got.warnings[0].contains("分享笔记前先问你"), "{:?}", got.warnings);
        assert_eq!(std::fs::read_to_string(d.join(".claude/settings.json")).unwrap(), "{broken");
        // OpenCode: its rules in its config, last, as the last that matches wins; comments and trailing commas are its
        // (review I2), and stay.
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("opencode.json"), "{\n  // mine\n  \"model\": \"m\",\n  \"permissions\": [\n    {\"action\": \"read\", \"resource\": \"*\", \"effect\": \"allow\"},\n  ],\n}\n").unwrap();
        assert_eq!(install(t.path(), &h("opencode"), Some(local)).unwrap().guarded, [t.path().join("opencode.json")]);
        let text = std::fs::read_to_string(t.path().join("opencode.json")).unwrap();
        let v = crate::jsonc::value(&crate::jsonc::parse(&text).unwrap());
        assert!(text.contains("// mine"), "{text}");
        assert_eq!(v["model"], "m");
        assert_eq!(
            v["permissions"],
            serde_json::json!([
                {"action": "read", "resource": "*", "effect": "allow"},
                {"action": "read", "resource": "/u/rapp/local/*", "effect": "deny"},
                {"action": "edit", "resource": "/u/rapp/local/*", "effect": "deny"}
            ])
        );
        // A settings file nested too deep is said, not followed down (review N1).
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join(".claude")).unwrap();
        let deep = format!("{{\"a\": {}{}}}", "[".repeat(10_000), "]".repeat(10_000));
        std::fs::write(t.path().join(".claude/settings.json"), &deep).unwrap();
        let got = install(t.path(), &h("claude"), Some(local)).unwrap();
        assert!(got.guarded.is_empty() && got.warnings.len() == 1, "{:?}", got.warnings);
        // Both: OpenCode reads opencode.jsonc after opencode.json, so the rules go there, last (review N4).
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("opencode.json"), "{}").unwrap();
        std::fs::write(t.path().join("opencode.jsonc"), "{}").unwrap();
        assert_eq!(install(t.path(), &h("opencode"), Some(local)).unwrap().guarded, [t.path().join("opencode.jsonc")]);
        assert_eq!(std::fs::read_to_string(t.path().join("opencode.json")).unwrap(), "{}");
        // Only opencode.jsonc: that one.
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("opencode.jsonc"), "// mine\n{}").unwrap();
        assert_eq!(install(t.path(), &h("opencode"), Some(local)).unwrap().guarded, [t.path().join("opencode.jsonc")]);
        assert!(!t.path().join("opencode.json").exists());
        // Rules of the older shape, or a file it cannot read: left, and said; nothing fails.
        for text in [r#"{"permission":{"edit":"ask"}}"#, "{ nope"] {
            let t = tempfile::tempdir().unwrap();
            std::fs::write(t.path().join("opencode.json"), text).unwrap();
            let got = install(t.path(), &h("opencode"), Some(local)).unwrap();
            assert!(got.guarded.is_empty() && got.warnings.len() == 1, "{text}: {:?}", got.warnings);
            assert_eq!(std::fs::read_to_string(t.path().join("opencode.json")).unwrap(), text);
        }
        // Codex, Antigravity and the others have nothing in the Host directory for it; no data directory, nothing.
        for p in ["codex", "agy", "gemini"] {
            let t = tempfile::tempdir().unwrap();
            assert!(install(t.path(), &h(p), Some(local)).unwrap().guarded.is_empty(), "{p}");
            assert!(!t.path().join(".claude/settings.json").exists() && !t.path().join("opencode.json").exists());
        }
        // No data directory: Claude Code still gets the rules for notemd share, and only those.
        let t = tempfile::tempdir().unwrap();
        assert_eq!(install(t.path(), &h("claude"), None).unwrap().guarded, [t.path().join(".claude/settings.json")]);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(t.path().join(".claude/settings.json")).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({"permissions": {"ask": ASK_SHARE}}));
    }

    /// notemd-share spec §2: the two `ask` rules go in once, in place; what the user wrote stays as it was, `allow` too.
    #[test]
    fn notemd_share_is_asked_in_claude_settings() {
        let h = Harness::parse("claude").unwrap();
        let t = tempfile::tempdir().unwrap();
        let (d, f) = (t.path(), t.path().join(".claude/settings.json"));
        std::fs::create_dir_all(d.join(".claude")).unwrap();
        let mine = "{\n  // mine\n  \"model\": \"x\",\n  \"permissions\": {\n    \"allow\": [\"Bash(notemd share *)\"],\n    \"ask\": [\"Bash(git push *)\"]\n  }\n}\n";
        std::fs::write(&f, mine).unwrap();
        assert_eq!(install(d, &h, None).unwrap().guarded, std::slice::from_ref(&f));
        let once = std::fs::read_to_string(&f).unwrap();
        let v = jsonc::value(&jsonc::parse(&once).unwrap());
        assert_eq!(v["permissions"]["ask"], serde_json::json!(["Bash(git push *)", ASK_SHARE[0], ASK_SHARE[1]]));
        assert_eq!(v["permissions"]["allow"], serde_json::json!(["Bash(notemd share *)"]), "allow is the user's");
        assert!(once.starts_with("{\n  // mine\n  \"model\"") && once.find("\"allow\"") < once.find("\"ask\""), "{once}");
        assert_eq!(once.replace(&format!(",\n      \"{}\",\n      \"{}\"", ASK_SHARE[0], ASK_SHARE[1]), ""), mine, "nothing else changed");
        assert!(install(d, &h, None).unwrap().guarded.is_empty(), "again: nothing to add");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), once);
    }

    /// notemd-share spec §3: what is missing is put back, and said; nothing missing, nothing written.
    #[test]
    fn ask_share_puts_back_what_is_missing() {
        let t = tempfile::tempdir().unwrap();
        let (d, f) = (t.path(), t.path().join(".claude/settings.json"));
        assert_eq!(ask_share(d), Ok(ASK_SHARE.to_vec()), "no file: made");
        let full = std::fs::read(&f).unwrap();
        assert_eq!(ask_share(d), Ok(vec![]), "there already");
        assert_eq!(std::fs::read(&f).unwrap(), full);
        std::fs::write(&f, format!("\u{feff}{{\n  // mine\n  \"permissions\": {{\"ask\": [\"{}\"]}},\n  \"model\": \"x\"\n}}\n", ASK_SHARE[1])).unwrap();
        assert_eq!(ask_share(d), Ok(vec![ASK_SHARE[0]]), "only the one taken out");
        let got = std::fs::read_to_string(&f).unwrap();
        assert!(got.starts_with('\u{feff}') && got.contains("// mine") && got.contains("\"model\": \"x\""), "{got}");
        assert_eq!(jsonc::value(&jsonc::parse(got.trim_start_matches('\u{feff}')).unwrap())["permissions"]["ask"], serde_json::json!([ASK_SHARE[1], ASK_SHARE[0]]));
        std::fs::write(&f, "{ not json").unwrap();
        assert!(ask_share(d).is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ not json", "left as it was");
    }

    /// Review I1: settings it cannot add to do not leave the switch half done: `watch` gets the new place and the rule
    /// files' marks are refreshed all the same.
    #[test]
    fn settings_it_cannot_read_leave_no_half_install() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("rapp-host.json"), "{\n  \"version\": 1,\n  \"watch\": [\"AGENTS.md\", \"rapp-host.json\"]\n}\n").unwrap();
        install(d, &h("codex"), None).unwrap();
        crate::round::init(d, &[], "host", chrono::Local::now().date_naive()).unwrap();
        std::fs::create_dir_all(d.join(".claude")).unwrap();
        std::fs::write(d.join(".claude/settings.json"), "{broken").unwrap();
        let got = install(d, &h("claude"), Some(Path::new("/u/rapp/local"))).unwrap();
        assert_eq!(got.warnings.len(), 1);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("rapp-host.json")).unwrap()).unwrap();
        assert_eq!(v["watch"], serde_json::json!(["AGENTS.md", "rapp-host.json", ".claude/skills"]));
        assert_eq!(crate::round::view_rules(d).unwrap(), Vec::<String>::new());
    }

    /// A Windows path as Claude Code's rules write it.
    #[test]
    fn rule_paths() {
        assert_eq!(rule_path("/u/rapp/local"), "//u/rapp/local");
        assert_eq!(rule_path(r"C:\Users\a\rapp\local"), "//c/Users/a/rapp/local");
        assert_eq!(slashed(r"C:\Users\a\rapp\local"), "C:/Users/a/rapp/local");
    }

    /// Review R5: a place newly watched is taken as it is; what was in it already wakes nobody.
    #[test]
    fn a_newly_watched_place_is_taken_as_it_is() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("rapp-host.json"), "{\n  \"version\": 1,\n  \"watch\": [\"rapp-host.json\"]\n}\n").unwrap();
        crate::round::init(d, &[], "host", chrono::Local::now().date_naive()).unwrap();
        std::fs::create_dir_all(d.join(".agents/skills/mine")).unwrap();
        std::fs::write(d.join(".agents/skills/mine/SKILL.md"), "我的\n").unwrap();
        install(d, &Harness::parse("agy").unwrap(), None).unwrap();
        assert_eq!(crate::round::view_rules(d).unwrap(), Vec::<String>::new());
        // What comes in later does.
        std::fs::write(d.join(".agents/skills/mine/more.md"), "再加\n").unwrap();
        assert_eq!(crate::round::view_rules(d).unwrap().len(), 1);
    }

    /// Review R3: a skill file is install's only while it is, whole, a text install wrote (`\r\n` read as `\n`); one the
    /// user changed anywhere is theirs.
    #[test]
    fn only_a_skill_as_written_whole_is_taken_away() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        install(d, &h("claude"), None).unwrap();
        let patrol = d.join(".claude/skills/rapp-host-patrol/SKILL.md");
        let dispatch = d.join(".claude/skills/rapp-host-dispatch/SKILL.md");
        std::fs::write(&patrol, format!("{}\n我加的一句\n", SKILLS[0])).unwrap();
        std::fs::write(&dispatch, SKILLS[1].replace('\n', "\r\n")).unwrap();
        let got = install(d, &h("codex"), None).unwrap();
        let who = d.join(".claude/skills/rapp-host-who/SKILL.md");
        let maze = d.join(".claude/skills/rapp-host-maze/SKILL.md");
        let mut want = vec![dispatch, who, maze];
        want.extend(all_names()[4..].iter().map(|n| d.join(format!(".claude/skills/{n}/SKILL.md"))));
        assert_eq!(got.removed, want, "the changed one stays, the CRLF one and the untouched ones go");
        assert!(patrol.is_file());
        // What an older rApp wrote, with nothing recorded: one of the texts it shipped.
        let t = tempfile::tempdir().unwrap();
        let old = t.path().join(".claude/skills/rapp-host-patrol/SKILL.md");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, SKILLS[0]).unwrap();
        let mine = t.path().join(".claude/skills/rapp-host-dispatch/SKILL.md");
        std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
        std::fs::write(&mine, "---\nname: rapp-host-dispatch\ndescription: 我的\n---\n我自己写的\n").unwrap();
        assert_eq!(install(t.path(), &h("codex"), None).unwrap().removed, [old]);
        assert!(mine.is_file());
    }

    /// Every text of the skills is in `SHIPPED`: a Host that has it from an older rApp, with nothing recorded, still
    /// gets it taken away. A skill changed: add the new text's tag.
    #[test]
    fn the_skills_are_shipped() {
        // What 0.15.184–0.15.188 shipped: made in a merge, which `git log -- <file>` does not list (review I3).
        for d in ["4a44e5b4c7937328", "4d9124e9caa4432e"] {
            assert!(SHIPPED.contains(&d), "{d}");
        }
        for src in SKILLS {
            assert!(SHIPPED.contains(&digest(src.as_bytes()).as_str()), "add {} to SHIPPED", digest(src.as_bytes()));
        }
    }

    /// A Host whose rapp-host.json names what it watches gets the place of its new skills watched too.
    #[test]
    fn deny_osascript_adds_the_entry_once_in_place() {
        let t = tempfile::tempdir().unwrap();
        let (d, f) = (t.path(), t.path().join(".claude/settings.json"));
        assert_eq!(deny_osascript(d), Ok(true), "no file: made");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["permissions"]["deny"], serde_json::json!([DENY_OSASCRIPT]));
        assert_eq!(deny_osascript(d), Ok(false), "there already");
        std::fs::write(&f, "{\n  // mine\n  \"permissions\": {\"deny\": [\"Read(./.env)\"]},\n  \"model\": \"x\"\n}\n").unwrap();
        assert_eq!(deny_osascript(d), Ok(true));
        let got = std::fs::read_to_string(&f).unwrap();
        assert!(got.contains("// mine") && got.contains("\"model\": \"x\""), "{got}");
        assert_eq!(jsonc::value(&jsonc::parse(&got).unwrap())["permissions"]["deny"], serde_json::json!(["Read(./.env)", DENY_OSASCRIPT]));
        std::fs::write(&f, "{ not json").unwrap();
        assert!(deny_osascript(d).is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ not json", "left as it was");
    }

    #[test]
    fn install_watches_where_it_wrote() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("rapp-host.json"), "{\n  \"version\": 1,\n  \"watch\": [\"AGENTS.md\", \"rapp-host.json\"]\n}\n").unwrap();
        let got = install(d, &h("agy"), None).unwrap();
        assert!(got.wrote.contains(&d.join("rapp-host.json")), "{got:?}");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("rapp-host.json")).unwrap()).unwrap();
        assert_eq!(v["watch"], serde_json::json!(["AGENTS.md", "rapp-host.json", ".agents/skills"]));
        assert!(!install(d, &h("agy"), None).unwrap().wrote.contains(&d.join("rapp-host.json")), "already watched");
        // None named (the defaults watch it), or no rapp-host.json: left alone.
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("rapp-host.json"), "{}").unwrap();
        install(t.path(), &h("agy"), None).unwrap();
        assert_eq!(std::fs::read_to_string(t.path().join("rapp-host.json")).unwrap(), "{}");
        let t = tempfile::tempdir().unwrap();
        install(t.path(), &h("agy"), None).unwrap();
        assert!(!t.path().join("rapp-host.json").exists());
    }
}
