//! The AI tools a Host may run (Host settings spec §3.3 岗位): one table, in the order the app lists them. The
//! service and `rapp host install` read it from here; the app gets it through `host_get`. A program not in the table
//! may run a Host too: the user names it, and its skills go into `AGENTS.md`.

/// Where a tool reads the Host's skills from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skills {
    /// `.claude/skills/<name>/SKILL.md`, the source file as it is.
    ClaudeSkills,
    /// `.agents/skills/<name>/SKILL.md`, the source file as it is (Antigravity's workspace skills; checked with agy
    /// 1.5.28 on 2026-12-11).
    AgentsSkills,
    /// A block of `AGENTS.md`.
    AgentsMd,
}

impl Skills {
    /// The place in the Host's directory, as `host_get` says it.
    pub fn place(self) -> &'static str {
        match self {
            Skills::ClaudeSkills => ".claude/skills",
            Skills::AgentsSkills => ".agents/skills",
            Skills::AgentsMd => "AGENTS.md",
        }
    }
}

/// One AI tool: its program (the first word of the Host's start command), its name on screen, and its skills.
#[derive(Debug, PartialEq)]
pub struct Tool {
    pub program: &'static str,
    pub name: &'static str,
    pub skills: Skills,
}

pub const TOOLS: [Tool; 5] = [
    Tool { program: "claude", name: "Claude Code", skills: Skills::ClaudeSkills },
    Tool { program: "codex", name: "Codex", skills: Skills::AgentsMd },
    Tool { program: "opencode", name: "OpenCode", skills: Skills::AgentsMd },
    Tool { program: "agy", name: "Antigravity", skills: Skills::AgentsSkills },
    // It reads AGENTS.md as well: its skills go to one place only.
    Tool { program: "dsh-tui", name: "DeepSeek Harness", skills: Skills::AgentsSkills },
];

/// The table's row for `program`, in any case (Windows takes `Claude.exe` for `claude`).
pub fn find(program: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.program.eq_ignore_ascii_case(program))
}

/// Where `program` reads the skills from: the table's, else `AGENTS.md`.
pub fn skills_of(program: &str) -> Skills {
    find(program).map_or(Skills::AgentsMd, |t| t.skills)
}

/// The longest program name taken.
pub const PROGRAM_MAX: usize = 64;

/// What a program name may be, in words.
pub const PROGRAM_RULE: &str = "程序名只能用字母、数字、.、_ 和 -，比如 gemini";

/// Whether `s` is a program's name that can be the first word of a start command and of nothing else: letters,
/// digits, `.`, `_` and `-`, not starting with `-` or `.` (no option, no `..`), at most [`PROGRAM_MAX`].
pub fn valid_program(s: &str) -> bool {
    s.len() <= PROGRAM_MAX
        && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_in_its_order() {
        let rows: Vec<_> = TOOLS.iter().map(|t| (t.program, t.name, t.skills)).collect();
        assert_eq!(
            rows,
            [
                ("claude", "Claude Code", Skills::ClaudeSkills),
                ("codex", "Codex", Skills::AgentsMd),
                ("opencode", "OpenCode", Skills::AgentsMd),
                ("agy", "Antigravity", Skills::AgentsSkills),
                ("dsh-tui", "DeepSeek Harness", Skills::AgentsSkills),
            ]
        );
        assert_eq!(find("agy").map(|t| t.name), Some("Antigravity"));
        assert!(find("gemini").is_none());
        assert_eq!(skills_of("gemini"), Skills::AgentsMd, "one the table does not have: AGENTS.md");
        assert_eq!(skills_of("claude"), Skills::ClaudeSkills);
        assert_eq!(skills_of("Claude"), Skills::ClaudeSkills, "Windows writes the program as it likes");
        assert_eq!(find("AGY").map(|t| t.program), Some("agy"));
        assert_eq!([Skills::ClaudeSkills.place(), Skills::AgentsSkills.place(), Skills::AgentsMd.place()], [".claude/skills", ".agents/skills", "AGENTS.md"]);
    }

    #[test]
    fn programs_are_plain_words() {
        for ok in ["claude", "gemini", "qwen-code", "kimi_2", "cli.js", "A1", "_x"] {
            assert!(valid_program(ok), "{ok}");
        }
        let long = "a".repeat(PROGRAM_MAX + 1);
        for bad in ["", "-x", "a b", "x;y", "$(x)", "/usr/bin/claude", "..", ".x", "a/b", "a\\b", "名字", "x\n", long.as_str()] {
            assert!(!valid_program(bad), "{bad}");
        }
    }
}
