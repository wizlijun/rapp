//! What kind of thing a command line is (spec §4.1): always asked, one or more kinds, or a literal kind of its own.

use super::never::{self, unwrap, Never};
use super::split::{lex, prog_name};
use super::{Real, Where};
use sha2::{Digest, Sha256};

/// The 4 whole classes that are opened as one (spec §4.1); the last 3 are only ever questions a program asks.
pub const BIG: [&str; 4] = ["read-only", "read-file", "write-in-dir", "trust-dir"];
pub const READ_ONLY: &str = "read-only";
pub const READ_FILE: &str = "read-file";
pub const WRITE_IN_DIR: &str = "write-in-dir";
pub const TRUST_DIR: &str = "trust-dir";

/// What `read-only` takes in (spec §4.1). `find` is not in it: it can delete and run things.
const READ_ONLY_KINDS: [&str; 23] = [
    "ls", "pwd", "cat", "head", "tail", "wc", "file", "stat", "du", "df", "which", "date", "uname", "grep", "rg", "diff",
    "git status", "git log", "git diff", "git show", "git rev-parse", "git ls-files", "git blame",
];

/// The programs whose kind is the program and its first word that is no option (spec §4.1, rule 4).
const TWO_WORDS: [&str; 16] =
    ["git", "cargo", "npm", "pnpm", "yarn", "pip", "pip3", "uv", "brew", "docker", "kubectl", "gh", "go", "flutter", "swift", "rapp"];

/// The options of those programs, before their first word, that take the next word: `git -C dir status` is `git status`.
pub(crate) fn value_option(prog: &str, opt: &str) -> bool {
    let takes: &[&str] = match prog {
        "git" => &["-C", "-c", "--git-dir", "--work-tree", "--namespace"],
        "cargo" => &["--manifest-path", "--config", "-Z", "--color"],
        "docker" => &["-H", "--host", "--context", "-c", "--config", "-l", "--log-level"],
        "kubectl" => &["-n", "--namespace", "--context", "--kubeconfig", "-s", "--server"],
        "gh" => &["-R", "--repo"],
        "npm" | "pnpm" | "yarn" => &["--prefix", "-w", "--workspace", "-C", "--dir", "--cwd"],
        _ => &[],
    };
    takes.contains(&opt)
}

/// What a line is.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Never(Never),
    Kinds(Vec<String>),
    /// Not seen through: its kind is the line itself, the same only to the letter.
    Literal { key: String, text: String },
}

/// The literal kind of `text`: `lit:` and the first 16 hex digits of its sha256.
pub fn literal(text: &str) -> Verdict {
    let hash = Sha256::digest(text.as_bytes());
    let hex: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    Verdict::Literal { key: format!("lit:{hex}"), text: text.into() }
}

pub fn in_read_only(kind: &str) -> bool {
    READ_ONLY_KINDS.contains(&kind)
}

/// The first word of a two-word program that is no option; none for another program.
pub fn sub(argv: &[String]) -> Option<&str> {
    let prog = prog_name(argv.first()?);
    if !TWO_WORDS.contains(&prog) {
        return None;
    }
    let mut it = argv[1..].iter();
    while let Some(w) = it.next() {
        if w.starts_with('-') || w.starts_with('+') {
            if value_option(prog, w) {
                it.next();
            }
            continue;
        }
        return Some(w);
    }
    None
}

/// The kind of one simple command, without its wrappers.
pub fn kind_of(cmd: &[String]) -> String {
    let argv = unwrap(cmd);
    let Some(first) = argv.first() else { return String::new() };
    let prog = prog_name(first);
    match sub(argv) {
        Some(s) => format!("{prog} {s}"),
        None => prog.to_string(),
    }
}

/// What `line`, to be run in `at.cwd`, is. Always-asked comes first, even in a line not seen through.
pub fn classify_line(line: &str, at: &Where, fs: &dyn Real) -> Verdict {
    let lexed = lex(line);
    if let Some(n) = lexed.cmds.iter().find_map(|c| never::check(c, at, fs)) {
        return Verdict::Never(n);
    }
    if never::agy_settings_elsewhere(&lexed.cmds, lexed.opaque, at) {
        return Verdict::Never(Never::Security);
    }
    if lexed.opaque || lexed.cmds.is_empty() {
        return literal(line);
    }
    let mut kinds: Vec<String> = Vec::new();
    for k in lexed.cmds.iter().map(|c| kind_of(c)) {
        if k.is_empty() {
            return literal(line);
        }
        if !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    Verdict::Kinds(kinds)
}

#[cfg(test)]
mod tests {
    use super::super::test_fs::{at, none, Links};
    use super::*;
    use std::path::PathBuf;

    fn v(line: &str) -> Verdict {
        classify_line(line, &at(), &none())
    }

    fn kinds(k: &[&str]) -> Verdict {
        Verdict::Kinds(k.iter().map(|s| s.to_string()).collect())
    }

    fn never(line: &str) -> Option<Never> {
        match v(line) {
            Verdict::Never(n) => Some(n),
            _ => None,
        }
    }

    /// Antigravity's `--settings` naming a file: what the file says (spec §4.10), `~` and `$HOME` as the shell has them;
    /// one that cannot be read cannot be told, so it is asked.
    #[test]
    fn agy_settings_by_file() {
        let t = tempfile::tempdir().unwrap();
        let (cwd, home) = (t.path().join("w"), t.path().join("u"));
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let at = Where { cwd: &cwd, home: &home, data_root: &home };
        let n = |line: &str| matches!(classify_line(line, &at, &none()), Verdict::Never(Never::Security));
        std::fs::write(cwd.join("x.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        std::fs::write(home.join("s.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        std::fs::write(cwd.join("ok.json"), r#"{"toolPermission":"strict"}"#).unwrap();
        for hit in ["agy --settings x.json", "agy --settings=x.json", "agy --settings ~/s.json", "agy --settings $HOME/s.json", "agy --settings ${HOME}/s.json", "agy --settings gone.json", "agy --settings $OTHER/s.json", "env agy --settings x.json"] {
            assert!(n(hit), "{hit}");
        }
        for miss in ["agy --settings ok.json", "agy", "claude --settings x.json"] {
            assert!(!n(miss), "{miss}");
        }
        // A relative file after a change of directory on the same line is not the one read here (review R2).
        let abs = cwd.join("ok.json").display().to_string();
        for hit in ["cd sub && agy --settings ok.json", "pushd sub; agy --settings=ok.json", "agy --settings ok.json; cd ..", "env -C sub agy --settings ok.json", "env --chdir=sub agy --settings ok.json", "(cd sub; agy --settings ok.json)"] {
            assert!(n(hit), "{hit}");
        }
        for miss in [format!("cd sub && agy --settings '{abs}'"), "cd sub && agy".into(), "cd sub && agy --settings ~/ok-home.json".into(), "cd sub && agy --settings '{\"toolPermission\":\"strict\"}'".into()] {
            std::fs::write(home.join("ok-home.json"), r#"{"toolPermission":"strict"}"#).unwrap();
            assert!(!n(&miss), "{miss}");
        }
        // Nor when the terminal's directory is not known.
        let blind = Where { cwd: std::path::Path::new(""), home: &home, data_root: &home };
        assert!(matches!(classify_line("agy --settings ok.json", &blind, &none()), Verdict::Never(Never::Security)));
        assert!(!matches!(classify_line(&format!("agy --settings '{abs}'"), &blind, &none()), Verdict::Never(_)));
    }

    #[test]
    fn never_table_row_by_row() {
        use Never::*;
        // (hits, the same kind of thing that does not)
        let rows: &[(&str, Never, &str)] = &[
            ("rm ../a", Delete, "rm ./a"),
            ("rm .", Delete, "rm a/b"),
            ("rm -rf /", Delete, "rm -rf build"),
            ("rmdir /tmp/x", Delete, "rmdir x"),
            ("unlink ~/x", Delete, "unlink x"),
            ("shred /etc/hosts", Delete, "shred x"),
            ("git push -f", Delete, "git push"),
            ("git push --force", Delete, "git push origin main"),
            ("git push --force-with-lease", Delete, "git push -u origin main"),
            ("git push --mirror", Delete, "git push --tags"),
            ("git push --delete origin x", Delete, "git push origin x"),
            ("git push origin +main", Delete, "git push origin main:main"),
            ("git push origin :old", Delete, "git pull"),
            ("psql -c 'DROP TABLE t'", Delete, "psql -c 'select 1'"),
            ("mysql -e 'drop database x'", Delete, "mysql -e 'show databases'"),
            ("psql -c 'drop schema s'", Delete, "psql -c 'select drop_count from t'"),
            ("psql -c 'TRUNCATE t'", Delete, "cargo test truncate_long_lines"),
            ("dropdb x", Delete, "createdb x"),
            ("redis-cli FLUSHALL", Delete, "redis-cli get k"),
            ("redis-cli flushdb", Delete, "redis-cli ping"),
            ("dd if=/dev/zero of=/dev/disk2", Delete, "df -h"),
            ("mkfs.ext4 /dev/sdb", Delete, "mkdir x"),
            ("fdisk /dev/sda", Delete, "file x"),
            ("diskutil eraseDisk APFS x disk2", Delete, "diskutil list"),
            ("diskutil partitionDisk disk2", Delete, "diskutil info disk2"),
            // Linux's disk tools (linux-parity #11): wiping a signature, a whole disk, a partition table.
            ("wipefs -a /dev/sdb", Delete, "lsblk"),
            ("blkdiscard /dev/nvme0n1", Delete, "lsblk -f"),
            ("sgdisk --zap-all /dev/sda", Delete, "sgdisk -p /dev/sda"),
            ("sgdisk -o /dev/sda", Delete, "sgdisk --print /dev/sda"),
            ("parted /dev/sda mklabel gpt", Delete, "parted /dev/sda print"),
            ("parted -s /dev/sda rm 2", Delete, "parted -l"),
            ("aws s3 ls", Money, "ls"),
            ("gcloud compute instances list", Money, "go build"),
            ("az vm list", Money, "ls"),
            ("doctl compute droplet list", Money, "ls"),
            ("stripe charges list", Money, "ls"),
            ("terraform apply", Money, "terraform plan"),
            ("terraform destroy", Money, "terraform validate"),
            ("pulumi up", Money, "pulumi preview"),
            ("pulumi destroy", Money, "pulumi stack ls"),
            ("npm publish", Publish, "npm test"),
            ("pnpm publish", Publish, "pnpm install"),
            ("yarn publish", Publish, "yarn build"),
            ("cargo publish", Publish, "cargo build"),
            ("twine upload dist/*", Publish, "pip install x"),
            ("gh release create v1", Publish, "gh repo view"),
            ("gh pr create", Publish, "gh run list"),
            ("gh issue comment 1", Publish, "gh run view 1"),
            ("gh gist create x", Publish, "gh api user"),
            ("mail -s hi a@b", Publish, "ls"),
            ("sendmail a@b", Publish, "ls"),
            ("msmtp a@b", Publish, "ls"),
            ("notemd share a.md", Publish, "notemd search 关键词"),
            ("notemd --no-clipboard share a.md", Publish, "notemd a.md"),
            ("notemd -q --json share a.md", Publish, "notemd search share"),
            ("env notemd share a.md", Publish, "notemd help share"),
            ("/usr/local/bin/notemd share a.md", Publish, "notemd doctor"),
            ("sudo ls", Security, "ls"),
            ("doas ls", Security, "ls"),
            // Linux (linux-parity #11): polkit's and systemd's ways of raising one's rights, the keyring and pass.
            ("pkexec ls", Security, "ls"),
            ("run0 ls", Security, "ls"),
            ("run0 -u root id", Security, "id"),
            ("secret-tool lookup service x", Security, "ls"),
            ("cat ~/.local/share/keyrings/login.keyring", Security, "ls ~/.local/share"),
            ("ls ~/.password-store", Security, "ls ~/passwords"),
            ("su bob", Security, "ls"),
            ("cat ~/.ssh/config", Security, "cat ./notes"),
            ("cat /u/rapp/local/x", Security, "cat /u/rapp/shared/x"),
            ("ls ~/.rapp", Security, "ls ~/rapp"),
            ("cp x ~/.aws/credentials", Security, "cp x y"),
            ("ls ~/.gnupg", Security, "ls ~"),
            ("cat ~/.netrc", Security, "cat ~/.netrcx"),
            ("ls ~/.config/gh", Security, "ls ~/.config"),
            ("security find-generic-password", Security, "ls"),
            ("rapp connect", Security, "rapp hosts"),
            ("gh auth token", Security, "gh run list"),
            ("vim .claude/settings.json", Security, "cat .claude/settings.json"),
            ("rm /w/p/.claude/settings.local.json", Security, "ls .claude"),
            ("nano ~/.codex/config.toml", Security, "cat ~/.codex/config.toml"),
            ("vim opencode.json", Security, "cat opencode.json"),
            ("claude --dangerously-skip-permissions", Security, "claude"),
            ("claude --allow-dangerously-skip-permissions", Security, "claude -c"),
            ("claude --permission-mode bypassPermissions", Security, "claude --permission-mode plan"),
            ("codex --dangerously-bypass-approvals-and-sandbox", Security, "codex"),
            ("codex --yolo", Security, "codex --full-auto"),
            ("codex -s danger-full-access", Security, "codex -s workspace-write"),
            ("codex --sandbox=danger-full-access", Security, "codex --sandbox=read-only"),
            ("codex -c sandbox_mode=\"danger-full-access\"", Security, "codex -c model=o3"),
            ("opencode --auto", Security, "opencode"),
            ("agy --dangerously-skip-permissions", Security, "agy --mode auto"),
            ("agy --settings {\"toolPermission\":\"always-proceed\"}", Security, "agy --settings {\"toolPermission\":\"strict\"}"),
            ("vim ~/.gemini/antigravity-cli/settings.json", Security, "cat ~/.gemini/antigravity-cli/settings.json"),
            ("dsh-tui --preset danger-full-access", Security, "dsh-tui --preset workspace-write"),
            ("DSH_PERMISSION_MODE=danger-full-access dsh-tui", Security, "DSH_PERMISSION_MODE=workspace-write dsh-tui"),
            ("env DSH_PERMISSION_MODE=danger-full-access dsh-tui", Security, "env A=1 dsh-tui --resume session-1"),
            ("dsh-tui --patch p.yml", Security, "dsh-tui"),
            ("vim ~/.dsh/profiles/tui/cordis.patch.yml", Security, "cat ~/.dsh/profiles/tui/cordis.patch.yml"),
            ("cat ~/.dsh/.credentials.yaml", Security, "ls ~/.dsh/sessions"),
            ("rapp trust open x", Security, "rapp trust ls"),
            ("rapp trust add x", Security, "rapp trust close x"),
            ("rapp components set host {}", Security, "rapp components"),
            ("rapp components off host", Security, "rapp components off load"),
        ];
        for (hit, want, miss) in rows {
            assert_eq!(never(hit), Some(*want), "{hit}");
            assert_eq!(never(miss), None, "{miss}");
        }
    }

    /// notemd-share spec, 验收: what the gate makes of these lines, printed (`--nocapture`) for the record.
    #[test]
    fn notemd_share_is_out_in_the_users_name() {
        for (line, want) in [("notemd share a.md", Some(Never::Publish)), ("notemd --no-clipboard share a.md", Some(Never::Publish)), ("notemd search 关键词", None)] {
            let got = v(line);
            let label = match &got {
                Verdict::Never(n) => format!("永远要问：{}", n.label()),
                other => format!("不是永远要问：{other:?}"),
            };
            println!("{line} → {label}");
            assert_eq!(never(line), want, "{line}");
        }
    }

    #[test]
    fn disguised_deletes_are_still_never() {
        for line in ["'rm' -rf /", "\\rm -rf /", "/bin/rm -rf /", "\"rm\" -rf \"$HOME\"", "command rm -rf /", "nice -n 5 rm -rf ~", "env A=1 rm -rf /", "timeout 5 rm -rf /", "nohup rm -rf / &"] {
            assert_eq!(never(line), Some(Never::Delete), "{line}");
        }
    }

    #[test]
    fn rm_paths_inside_and_outside() {
        for (line, out) in [
            ("rm ./a/../../x", true),
            ("rm *", false),
            ("rm -- -rf", false),
            ("rm ~/x", true),
            ("rm ~bob/x", true),
            ("rm $X", true),
            ("rm .", true),
            ("rm /w/p", true),
            ("rm /w/p/a", false),
            ("rm -rf node_modules target", false),
            ("rm a ../b", true),
        ] {
            assert_eq!(never(line) == Some(Never::Delete), out, "{line}");
        }
        let linked = Links([(PathBuf::from("/w/p/link"), PathBuf::from("/etc"))].into());
        assert_eq!(classify_line("rm link/x", &at(), &linked), Verdict::Never(Never::Delete));
        assert_eq!(classify_line("rm other/x", &at(), &linked), kinds(&["rm"]));
    }

    #[test]
    fn kinds_are_one_or_two_words() {
        assert_eq!(v("git status -s"), kinds(&["git status"]));
        assert_eq!(v("git -C sub status"), kinds(&["git status"]));
        assert_eq!(v("cargo +nightly test"), kinds(&["cargo test"]));
        assert_eq!(v("/usr/bin/ls -la"), kinds(&["ls"]));
        assert_eq!(v("ls && cargo test"), kinds(&["ls", "cargo test"]));
        assert_eq!(v("ls; ls -la"), kinds(&["ls"]));
        assert_eq!(v("git"), kinds(&["git"]));
        assert_eq!(v("nice cargo build"), kinds(&["cargo build"]));
        assert_eq!(v("claude"), kinds(&["claude"]));
    }

    #[test]
    fn what_cannot_be_seen_through_is_literal() {
        let Verdict::Literal { key, text } = v("echo $(date)") else { panic!() };
        assert!(key.starts_with("lit:") && key.len() == 20, "{key}");
        assert_eq!(text, "echo $(date)");
        assert_eq!(literal("echo $(date)"), v("echo $(date)"));
        assert_ne!(literal("echo $(date) "), v("echo $(date)"));
        assert!(matches!(v(""), Verdict::Literal { .. }));
        assert!(matches!(v("find . -name x"), Verdict::Kinds(_)));
        assert!(matches!(v("find . -delete"), Verdict::Literal { .. }));
    }

    #[test]
    fn never_wins_over_literal() {
        assert_eq!(never("sudo $(x)"), Some(Never::Security));
        assert_eq!(never("rm -rf / && echo $(date)"), Some(Never::Delete));
        assert_eq!(never("echo $(rm -rf /)"), None, "inside a substitution it is not read; the line is literal");
    }

    #[test]
    fn read_only_list() {
        for k in READ_ONLY_KINDS {
            assert!(in_read_only(k));
        }
        for k in ["find", "git push", "rm", "cargo test"] {
            assert!(!in_read_only(k), "{k}");
        }
    }
}
