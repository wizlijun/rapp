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

/// Writes the skills into the Host's directory `dir`; the files written.
pub fn install(dir: &Path, harness: &Harness) -> Result<Vec<PathBuf>, String> {
    if !dir.is_dir() {
        return Err(format!("{} 不是目录", dir.display()));
    }
    let skills: Vec<Skill> = SKILLS.iter().filter_map(|s| skill(s)).collect();
    let mut wrote = Vec::new();
    match harness.skills() {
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
    crate::round::refresh_rules(dir, &wrote)?;
    Ok(wrote)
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

    #[test]
    fn install_claude_and_codex_block_replaced() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let w = install(d, &Harness::parse("claude").unwrap()).unwrap();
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
        let w = install(d, &h("agy")).unwrap();
        assert_eq!(w, [d.join(".agents/skills/rapp-host-patrol/SKILL.md"), d.join(".agents/skills/rapp-host-dispatch/SKILL.md")]);
        assert_eq!(std::fs::read_to_string(&w[1]).unwrap(), SKILLS[1]);
        assert!(!d.join("AGENTS.md").exists());
        for p in ["opencode", "gemini"] {
            let t = tempfile::tempdir().unwrap();
            assert_eq!(install(t.path(), &h(p)).unwrap(), [t.path().join("AGENTS.md")], "{p}");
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
    }
}
