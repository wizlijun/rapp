//! `rapp host install` (spec §9): the Host's skills, kept once in the repository and built into the command, written
//! the way each harness reads them (`tools::TOOLS`; one not in the table reads `AGENTS.md`).

use crate::store;
use crate::tools::{self, Skills};
use std::path::{Path, PathBuf};

/// The skills, as the repository has them: front matter (`name`, `description`), then the text.
pub const SKILLS: [&str; 2] = [include_str!("../../../integrations/host/rapp-host-patrol.md"), include_str!("../../../integrations/host/rapp-host-dispatch.md")];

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
}

/// Writes the skills into the Host's directory `dir` the way `harness` reads them, and takes away what it wrote for
/// another tool (only that: a skill file no longer as install writes it, and the rest of `AGENTS.md`, are left).
pub fn install(dir: &Path, harness: &Harness) -> Result<Installed, String> {
    if !dir.is_dir() {
        return Err(format!("{} 不是目录", dir.display()));
    }
    let skills: Vec<Skill> = SKILLS.iter().filter_map(|s| skill(s)).collect();
    let mut wrote = Vec::new();
    let mut removed = Vec::new();
    let to = harness.skills();
    match to {
        k @ (Skills::ClaudeSkills | Skills::AgentsSkills) => {
            for (s, src) in skills.iter().zip(SKILLS) {
                let p = dir.join(k.place()).join(s.name).join("SKILL.md");
                store::write_atomic(&p, src.as_bytes())?;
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
            store::write_atomic(&p, agents_md(&old, &skills).as_bytes())?;
            wrote.push(p);
        }
    }
    for k in [Skills::ClaudeSkills, Skills::AgentsSkills].into_iter().filter(|k| *k != to) {
        for s in &skills {
            let p = dir.join(k.place()).join(s.name).join("SKILL.md");
            let ours = std::fs::read_to_string(&p).is_ok_and(|t| t.starts_with(&format!("---\nname: {}\n", s.name)));
            if ours {
                std::fs::remove_file(&p).map_err(|e| format!("删不了 {}：{e}", p.display()))?;
                // Its folder only when nothing else is in it.
                let _ = p.parent().map(std::fs::remove_dir);
                removed.push(p);
            }
        }
    }
    if to != Skills::AgentsMd {
        let p = dir.join("AGENTS.md");
        if let Some(rest) = std::fs::read_to_string(&p).ok().and_then(|t| without_block(&t)) {
            match rest.trim().is_empty() {
                true => std::fs::remove_file(&p).map_err(|e| format!("删不了 {}：{e}", p.display()))?,
                false => store::write_atomic(&p, rest.as_bytes())?,
            }
            removed.push(p);
        }
    }
    if watch_place(dir, to.place())? {
        wrote.push(dir.join(crate::config::FILE));
    }
    let touched: Vec<PathBuf> = wrote.iter().chain(&removed).cloned().collect();
    crate::round::refresh_rules(dir, &touched)?;
    Ok(Installed { wrote, removed })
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

    #[test]
    fn install_claude_and_codex_block_replaced() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let w = install(d, &Harness::parse("claude").unwrap()).unwrap().wrote;
        assert_eq!(w.len(), 2);
        assert_eq!(std::fs::read_to_string(d.join(".claude/skills/rapp-host-patrol/SKILL.md")).unwrap(), SKILLS[0]);
        std::fs::write(d.join("AGENTS.md"), "# 我的说明\n\n别动这句。").unwrap();
        install(d, &Harness::parse("codex").unwrap()).unwrap();
        let a = std::fs::read_to_string(d.join("AGENTS.md")).unwrap();
        assert!(a.starts_with("# 我的说明\n\n别动这句。\n\n<!-- rapp host install: begin -->"), "{a}");
        assert!(a.contains("## rapp-host-patrol\n\n什么时候用：") && a.contains("\n### 被叫醒以后怎么处理\n") && a.contains("\n#### 1 按原因处理\n"));
        assert!(a.contains("```\nrapp host status\n```"), "code is left alone");
        // Again, with words after the block: one block, the rest kept.
        std::fs::write(d.join("AGENTS.md"), format!("{a}\n后面的话\n")).unwrap();
        install(d, &Harness::parse("codex").unwrap()).unwrap();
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
        let w = install(d, &h("agy")).unwrap().wrote;
        assert_eq!(w, [d.join(".agents/skills/rapp-host-patrol/SKILL.md"), d.join(".agents/skills/rapp-host-dispatch/SKILL.md")]);
        assert_eq!(std::fs::read_to_string(&w[1]).unwrap(), SKILLS[1]);
        assert!(!d.join("AGENTS.md").exists());
        for p in ["opencode", "gemini"] {
            let t = tempfile::tempdir().unwrap();
            assert_eq!(install(t.path(), &h(p)).unwrap().wrote, [t.path().join("AGENTS.md")], "{p}");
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
        install(d, &Harness::parse("claude").unwrap()).unwrap();
        assert!(crate::round::view_rules(d).unwrap().is_empty());
        // Nor what a switch of tools takes away.
        for p in ["agy", "codex", "claude"] {
            install(d, &Harness::parse(p).unwrap()).unwrap();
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
        install(d, &h("codex")).unwrap();
        std::fs::create_dir_all(d.join(".agents/skills/mine")).unwrap();
        std::fs::write(d.join(".agents/skills/mine/SKILL.md"), "x").unwrap();
        let got = install(d, &h("agy")).unwrap();
        assert_eq!(got.removed, [d.join("AGENTS.md")]);
        assert_eq!(std::fs::read_to_string(d.join("AGENTS.md")).unwrap(), "# 我的说明\n");
        let got = install(d, &h("claude")).unwrap();
        assert_eq!(got.removed, [d.join(".agents/skills/rapp-host-patrol/SKILL.md"), d.join(".agents/skills/rapp-host-dispatch/SKILL.md")]);
        assert!(!d.join(".agents/skills/rapp-host-patrol").exists());
        assert!(d.join(".agents/skills/mine/SKILL.md").is_file(), "not install's: kept");
        // One the user changed into their own is not install's any more.
        std::fs::write(d.join(".claude/skills/rapp-host-patrol/SKILL.md"), "我自己的").unwrap();
        let got = install(d, &h("codex")).unwrap();
        assert_eq!(got.removed, [d.join(".claude/skills/rapp-host-dispatch/SKILL.md")]);
        assert_eq!(std::fs::read_to_string(d.join(".claude/skills/rapp-host-patrol/SKILL.md")).unwrap(), "我自己的");
        // An AGENTS.md that held only the skills goes with them.
        let t = tempfile::tempdir().unwrap();
        install(t.path(), &h("codex")).unwrap();
        assert_eq!(install(t.path(), &h("claude")).unwrap().removed, [t.path().join("AGENTS.md")]);
        assert!(!t.path().join("AGENTS.md").exists());
    }

    /// A Host whose rapp-host.json names what it watches gets the place of its new skills watched too.
    #[test]
    fn install_watches_where_it_wrote() {
        let h = |p: &str| Harness::parse(p).unwrap();
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("rapp-host.json"), "{\n  \"version\": 1,\n  \"watch\": [\"AGENTS.md\", \"rapp-host.json\"]\n}\n").unwrap();
        let got = install(d, &h("agy")).unwrap();
        assert!(got.wrote.contains(&d.join("rapp-host.json")), "{got:?}");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("rapp-host.json")).unwrap()).unwrap();
        assert_eq!(v["watch"], serde_json::json!(["AGENTS.md", "rapp-host.json", ".agents/skills"]));
        assert!(!install(d, &h("agy")).unwrap().wrote.contains(&d.join("rapp-host.json")), "already watched");
        // None named (the defaults watch it), or no rapp-host.json: left alone.
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("rapp-host.json"), "{}").unwrap();
        install(t.path(), &h("agy")).unwrap();
        assert_eq!(std::fs::read_to_string(t.path().join("rapp-host.json")).unwrap(), "{}");
        let t = tempfile::tempdir().unwrap();
        install(t.path(), &h("agy")).unwrap();
        assert!(!t.path().join("rapp-host.json").exists());
    }
}
