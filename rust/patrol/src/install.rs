//! `rapp host install` (spec §9): the Host's skills, kept once in the repository and built into the command, written
//! the way each harness reads them (`tools::TOOLS`; one not in the table reads `AGENTS.md`).

use crate::store;
use crate::tools::{self, Skills};
use std::path::{Path, PathBuf};

/// The skills, as the repository has them: front matter (`name`, `description`), then the text.
pub const SKILLS: [&str; 2] = [include_str!("../../../integrations/host/rapp-host-patrol.md"), include_str!("../../../integrations/host/rapp-host-dispatch.md")];

/// Every text of the skills rApp has shipped, by `digest`, from the repository's history (2026-12-11): what an older
/// rApp wrote, before install kept a record of it, is still told from one the user changed. A skill changed: its new
/// tag goes here too (`the_skills_are_shipped`).
const SHIPPED: [&str; 24] = [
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
    /// The tool's settings given the rules that keep the Host off rApp's `local/` (`guard`), when they lacked some.
    pub guarded: Vec<PathBuf>,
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
            store::write_atomic(&p, agents_md(&old, &skills).as_bytes())?;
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
    let guarded = match local {
        Some(l) => guard(dir, harness.program(), l)?,
        None => Vec::new(),
    };
    let mut touched: Vec<PathBuf> = guarded.clone();
    if watch_place(dir, to.place())? {
        wrote.push(dir.join(crate::config::FILE));
        // Newly watched: what is in it already is taken as it is.
        touched.push(dir.join(to.place()));
    }
    touched.extend(wrote.iter().chain(&removed).cloned());
    crate::round::refresh_rules(dir, &touched)?;
    Ok(Installed { wrote, removed, guarded })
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

/// Puts `item` at the end of the array at `path` in `v` (made where missing) unless it is there; whether it did. A
/// value of another type on the way: none (the user's, left).
fn add_to(v: &mut serde_json::Value, path: &[&str], item: serde_json::Value) -> bool {
    let mut at = v;
    for k in path {
        if !at.is_object() {
            return false;
        }
        at = at.as_object_mut().unwrap().entry(k.to_string()).or_insert_with(|| if *k == path[path.len() - 1] { serde_json::json!([]) } else { serde_json::json!({}) });
    }
    match at.as_array_mut() {
        Some(a) if !a.contains(&item) => {
            a.push(item);
            true
        }
        _ => false,
    }
}

/// Reads a JSON object keeping its keys in order (the top level), or none when there is no file.
fn read_object(p: &Path) -> Result<Option<indexmap::IndexMap<String, serde_json::Value>>, String> {
    match std::fs::read_to_string(p) {
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).map(Some).map_err(|e| format!("{} 不是合法的 JSON（{e}），没改；改好再装一次", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("读不了 {}：{e}", p.display())),
    }
}

/// Gives the settings of `program` in the Host directory `dir` the rules that keep it off rApp's `local` (exec-permission
/// spec §4.12), adding only what is missing; the files written. Claude Code: its sandbox neither reads nor writes
/// `local`, except the token and the socket the `rapp` commands use, and its Read and Edit tools (Edit covers Write)
/// are denied there. OpenCode: its read and edit rules (its shell has no sandbox). The others have no such settings in
/// the Host directory.
fn guard(dir: &Path, program: &str, local: &Path) -> Result<Vec<PathBuf>, String> {
    let l = slashed(&local.to_string_lossy()).trim_end_matches('/').to_string();
    let native = local.to_string_lossy().trim_end_matches(['/', '\\']).to_string();
    let sep = if native.contains('\\') && !native.contains('/') { "\\" } else { "/" };
    let write = |p: &Path, m: &indexmap::IndexMap<String, serde_json::Value>| -> Result<(), String> {
        let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())? + "\n";
        store::write_atomic(p, text.as_bytes())
    };
    match tools::find(program).map(|t| t.program) {
        Some("claude") => {
            let p = dir.join(".claude").join("settings.json");
            let mut m = read_object(&p)?.unwrap_or_default();
            let mut v = serde_json::Value::Object(std::mem::take(&mut m).into_iter().collect());
            let mut changed = false;
            let rule = rule_path(&native);
            for (path, item) in [
                (&["sandbox", "filesystem", "denyRead"][..], native.clone()),
                (&["sandbox", "filesystem", "denyWrite"][..], native.clone()),
                (&["sandbox", "filesystem", "allowRead"][..], format!("{native}{sep}ipc.token")),
                (&["sandbox", "network", "allowUnixSockets"][..], format!("{native}{sep}ipc.sock")),
                (&["permissions", "deny"][..], format!("Read({rule}/**)")),
                (&["permissions", "deny"][..], format!("Edit({rule}/**)")),
            ] {
                changed |= add_to(&mut v, path, serde_json::json!(item));
            }
            if !changed {
                return Ok(Vec::new());
            }
            // The user's keys in their order, the new ones after.
            let mut out = read_object(&p)?.unwrap_or_default();
            for (k, val) in v.as_object().unwrap() {
                out.insert(k.clone(), val.clone());
            }
            write(&p, &out)?;
            Ok(vec![p])
        }
        Some("opencode") => {
            // One with comments cannot be rewritten as it is; one with rules of the older shape (`permission`) is
            // the user's to change.
            if dir.join("opencode.jsonc").exists() {
                return Ok(Vec::new());
            }
            let p = dir.join("opencode.json");
            let mut m = read_object(&p)?.unwrap_or_default();
            if m.contains_key("permission") {
                return Ok(Vec::new());
            }
            let mut v = serde_json::json!({"permissions": m.get("permissions").cloned().unwrap_or(serde_json::json!([]))});
            let mut changed = false;
            for action in ["read", "edit"] {
                changed |= add_to(&mut v, &["permissions"], serde_json::json!({"action": action, "resource": format!("{l}/*"), "effect": "deny"}));
            }
            if !changed {
                return Ok(Vec::new());
            }
            m.insert("permissions".into(), v["permissions"].take());
            write(&p, &m)?;
            Ok(vec![p])
        }
        _ => Ok(Vec::new()),
    }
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
        let w = install(d, &Harness::parse("claude").unwrap(), None).unwrap().wrote;
        assert_eq!(w.len(), 2);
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
        assert_eq!(w, [d.join(".agents/skills/rapp-host-patrol/SKILL.md"), d.join(".agents/skills/rapp-host-dispatch/SKILL.md")]);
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
        assert_eq!(got.removed, [d.join(".agents/skills/rapp-host-patrol/SKILL.md"), d.join(".agents/skills/rapp-host-dispatch/SKILL.md")]);
        assert!(!d.join(".agents/skills/rapp-host-patrol").exists());
        assert!(d.join(".agents/skills/mine/SKILL.md").is_file(), "not install's: kept");
        // One the user changed into their own is not install's any more.
        std::fs::write(d.join(".claude/skills/rapp-host-patrol/SKILL.md"), "我自己的").unwrap();
        let got = install(d, &h("codex"), None).unwrap();
        assert_eq!(got.removed, [d.join(".claude/skills/rapp-host-dispatch/SKILL.md")]);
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
        std::fs::write(d.join(".claude/settings.json"), r#"{"model":"x","permissions":{"allow":["Bash(ls)"],"deny":["Read(./.env)"]},"sandbox":{"enabled":true}}"#).unwrap();
        let got = install(d, &h("claude"), Some(local)).unwrap();
        assert_eq!(got.guarded, [d.join(".claude/settings.json")]);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join(".claude/settings.json")).unwrap()).unwrap();
        assert_eq!((&v["model"], &v["permissions"]["allow"], &v["sandbox"]["enabled"]), (&serde_json::json!("x"), &serde_json::json!(["Bash(ls)"]), &serde_json::json!(true)));
        assert_eq!(v["permissions"]["deny"], serde_json::json!(["Read(./.env)", "Read(//u/rapp/local/**)", "Edit(//u/rapp/local/**)"]));
        assert_eq!(v["sandbox"]["filesystem"]["denyRead"], serde_json::json!(["/u/rapp/local"]));
        assert_eq!(v["sandbox"]["filesystem"]["denyWrite"], serde_json::json!(["/u/rapp/local"]));
        assert_eq!(v["sandbox"]["filesystem"]["allowRead"], serde_json::json!(["/u/rapp/local/ipc.token"]));
        assert_eq!(v["sandbox"]["network"]["allowUnixSockets"], serde_json::json!(["/u/rapp/local/ipc.sock"]));
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys[0], "model", "the user's keys keep their order");
        // Again: nothing to add, nothing written.
        let before = std::fs::read(d.join(".claude/settings.json")).unwrap();
        assert!(install(d, &h("claude"), Some(local)).unwrap().guarded.is_empty());
        assert_eq!(std::fs::read(d.join(".claude/settings.json")).unwrap(), before);
        // A file that is no JSON object is not overwritten.
        std::fs::write(d.join(".claude/settings.json"), "{broken").unwrap();
        assert!(install(d, &h("claude"), Some(local)).is_err());
        assert_eq!(std::fs::read_to_string(d.join(".claude/settings.json")).unwrap(), "{broken");
        // OpenCode: its rules in opencode.json, last, as the last that matches wins.
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("opencode.json"), r#"{"model":"m","permissions":[{"action":"read","resource":"*","effect":"allow"}]}"#).unwrap();
        assert_eq!(install(t.path(), &h("opencode"), Some(local)).unwrap().guarded, [t.path().join("opencode.json")]);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(t.path().join("opencode.json")).unwrap()).unwrap();
        assert_eq!(v["model"], "m");
        assert_eq!(
            v["permissions"],
            serde_json::json!([
                {"action": "read", "resource": "*", "effect": "allow"},
                {"action": "read", "resource": "/u/rapp/local/*", "effect": "deny"},
                {"action": "edit", "resource": "/u/rapp/local/*", "effect": "deny"}
            ])
        );
        // One with comments, or rules of the older shape: left as it is.
        for (f, text) in [("opencode.jsonc", "// mine
{}"), ("opencode.json", r#"{"permission":{"edit":"ask"}}"#)] {
            let t = tempfile::tempdir().unwrap();
            std::fs::write(t.path().join(f), text).unwrap();
            assert!(install(t.path(), &h("opencode"), Some(local)).unwrap().guarded.is_empty(), "{f}");
            assert_eq!(std::fs::read_to_string(t.path().join(f)).unwrap(), text);
        }
        // Codex, Antigravity and the others have nothing in the Host directory for it; no data directory, nothing.
        for p in ["codex", "agy", "gemini"] {
            let t = tempfile::tempdir().unwrap();
            assert!(install(t.path(), &h(p), Some(local)).unwrap().guarded.is_empty(), "{p}");
            assert!(!t.path().join(".claude/settings.json").exists() && !t.path().join("opencode.json").exists());
        }
        let t = tempfile::tempdir().unwrap();
        assert!(install(t.path(), &h("claude"), None).unwrap().guarded.is_empty());
        assert!(!t.path().join(".claude/settings.json").exists());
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
        assert_eq!(got.removed, std::slice::from_ref(&dispatch), "the changed one stays, the CRLF one goes");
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
        for src in SKILLS {
            assert!(SHIPPED.contains(&digest(src.as_bytes()).as_str()), "add {} to SHIPPED", digest(src.as_bytes()));
        }
    }

    /// A Host whose rapp-host.json names what it watches gets the place of its new skills watched too.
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
