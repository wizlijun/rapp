//! `rapp term` as a program in a terminal runs it: the real `rapp-cli`, service and `rapp-term`, with windows of the test's
//! own.

use super::cli_bin;
use super::window::{script, Windows, ID, LONG};
use rapp_service::Service;
use serde_json::Value;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;

/// A device whose `rapp term` a test runs.
pub struct Rig {
    // Before the windows: dropped, it stops.
    pub svc: Service,
    windows: Windows,
}

impl std::ops::Deref for Rig {
    type Target = Windows;

    fn deref(&self) -> &Windows {
        &self.windows
    }
}

/// How a command ended.
#[derive(Debug)]
pub struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
}

/// One line of `ls`.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub state: String,
    pub seq: String,
    pub fg: String,
    pub cwd: String,
    pub by: String,
    /// `常驻` for one that stays, else `-`.
    pub keep: String,
}

impl Rig {
    pub async fn start() -> Rig {
        Rig::start_on(Windows::new()).await
    }

    pub async fn start_on(windows: Windows) -> Rig {
        // Built now, while no connection has to wait for it.
        cli_bin();
        let at = windows.root.display();
        // Keeps every line it gets.
        script(
            &windows.root.join("listen.sh"),
            &format!("while IFS= read -r line; do printf '%s\\n' \"$line\" >> '{at}/got'; done\n"),
        );
        // Keeps the answers to a permission, which is the first key it gets, pasted or not, and to a question, which is a
        // line: that begins with whatever came behind the key. Then it is done with them.
        script(
            &windows.root.join("ask.sh"),
            &format!(
                "stty -icanon\necho 'zqshown 1'\nprintf '\\033[?2004h\\033]7501;state=blocked:kind=permission\\007'\n\
                 IFS= read -r -n 1 key\nprintf '%s\\n' \"$key\" >> '{at}/got'\nprintf '\\033[?2004l\\033]7501;state=working\\007'\n\
                 stty icanon\necho 'zqshown 2'\nprintf '\\033]7501;state=blocked:kind=question\\007'\n\
                 IFS= read -r line\nprintf '%s\\n' \"$line\" >> '{at}/got'\nprintf '\\033]7501;state=working\\007'\n\
                 printf '\\033]7501;state=idle\\007'\nIFS= read -r line\n"
            ),
        );
        let svc = windows.service(None).await;
        Rig { svc, windows }
    }

    /// `rapp term <args>`, run in the terminal `me` or in none of rApp's.
    pub fn command(&self, me: Option<&str>, args: &[&str]) -> Command {
        let mut c = Command::new(cli_bin());
        c.arg("term").args(args).env("RAPP_LOCAL", self.home()).env_remove("RAPP_TERM").current_dir(&self.root);
        c.envs(me.map(|id| ("RAPP_TERM", id))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        c
    }

    pub async fn rapp(&self, me: Option<&str>, args: &[&str]) -> Ran {
        let o = tokio::time::timeout(LONG * 4, self.command(me, args).output()).await.expect("it ends").unwrap();
        let text = |b| String::from_utf8(b).unwrap();
        Ran { code: o.status.code().unwrap_or(-1), out: text(o.stdout), err: text(o.stderr) }
    }

    /// What a command that works prints.
    pub async fn ok(&self, me: Option<&str>, args: &[&str]) -> String {
        let r = self.rapp(me, args).await;
        assert!(r.code == 0 && r.err.is_empty(), "{args:?}: {r:?}");
        r.out
    }

    /// The one line a command that ends with `code` says.
    pub async fn refused(&self, me: Option<&str>, args: &[&str], code: i32) -> String {
        let r = self.rapp(me, args).await;
        assert!(r.code == code && r.out.is_empty() && r.err.lines().count() == 1, "not {code}: {args:?}: {r:?}");
        r.err
    }

    /// The id of the terminal that `open <args>` printed.
    pub async fn open(&self, me: Option<&str>, args: &[&str]) -> String {
        opened_on(&self.id, &self.ok(me, &[&["open"], args].concat()).await)
    }

    pub async fn ls(&self) -> Vec<Row> {
        rows(&self.ok(None, &["ls"]).await)
    }

    /// The terminals of another device, asked for from this one.
    pub async fn ls_on(&self, device: &str) -> Vec<Row> {
        rows(&self.ok(None, &["ls", device]).await)
    }

    pub async fn row(&self, id: &str) -> Row {
        self.ls().await.into_iter().find(|r| r.id == id).unwrap_or_else(|| panic!("no {id}"))
    }

    /// Waits for the terminals to have just these names, in any order. While one ends, `ls` may say that one does not answer.
    pub async fn until_names(&self, want: &[&str]) {
        let end = Instant::now() + LONG;
        loop {
            let ls = self.rapp(None, &["ls"]).await;
            if !ls.err.contains("有终端没有回应") {
                assert!(ls.code == 0 && ls.err.is_empty(), "{ls:?}");
                let mut names: Vec<String> = rows(&ls.out).into_iter().map(|r| r.name).collect();
                names.sort();
                if names == want {
                    return;
                }
            }
            assert!(Instant::now() < end, "never {want:?}: {ls:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Waits for `<root>/<file>` to have `n` lines; all it has.
    pub async fn until_lines(&self, file: &str, n: usize) -> Vec<String> {
        let end = Instant::now() + LONG;
        while self.lines(file).len() < n {
            assert!(Instant::now() < end, "never {n} lines in {file}: {:?}", self.lines(file));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.lines(file)
    }

    /// Every shell from now on does `line` before anything else.
    pub fn shells_first(&self, line: &str) {
        for f in [".zshrc", ".bash_profile"] {
            let rc = self.root.join("home").join(f);
            let text = std::fs::read_to_string(&rc).unwrap();
            std::fs::write(&rc, format!("{line}\n{text}")).unwrap();
        }
    }

    /// The terminal `w` that `me` opened, at the first question of `ask.sh`, and the number of that state.
    pub async fn asking(&self, me: &str, words: &[&str]) -> (String, String) {
        let w = self.open(Some(me), &[&["--name", "w", "--", "/bin/bash", "ask.sh"], words].concat()).await;
        assert_eq!(self.ok(None, &["wait", &w]).await, "blocked\n");
        let seq = self.row(&w).await.seq;
        (w, seq)
    }

    /// The number of the question of the terminal `id` that comes after `seq`.
    pub async fn next_question(&self, id: &str, seq: &str) -> String {
        assert_eq!(self.ok(None, &["wait", id, "--after", seq]).await, "blocked\n");
        self.row(id).await.seq
    }

    /// The lines of the trace, oldest first.
    pub fn trace(&self) -> Vec<Value> {
        let dir = self.root.join("devices").join(&self.id).join("term-log");
        let mut days: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().map(|e| e.unwrap().path()).collect();
        days.sort();
        let text: String = days.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    pub async fn until_traced(&self, n: usize) -> Vec<Value> {
        let end = Instant::now() + LONG;
        while self.trace().len() < n {
            assert!(Instant::now() < end, "never {n} lines: {:?}", self.trace());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.trace()
    }
}

fn rows(out: &str) -> Vec<Row> {
    let row = |l: &str| {
        let [id, name, state, seq, fg, cwd, by, keep] = l.split('\t').map(String::from).collect::<Vec<_>>().try_into().unwrap();
        Row { id, name, state, seq, fg, cwd, by, keep }
    };
    out.lines().map(row).collect()
}

/// The terminal's id in what `open` printed, `<device>/<id>`.
pub fn opened(out: &str) -> String {
    opened_on(ID, out)
}

/// The same for one opened on the device `device`.
pub fn opened_on(device: &str, out: &str) -> String {
    let id = out.strip_prefix(&format!("{device}/")).and_then(|s| s.strip_suffix('\n'));
    let id = id.filter(|s| s.strip_prefix("term:pty:").is_some_and(new_key));
    id.unwrap_or_else(|| panic!("{out:?}")).into()
}

/// Whether `k` is a key as new terminals get them: ten digits, `T` and two of 0–9 and A–Z.
fn new_key(k: &str) -> bool {
    let b = k.as_bytes();
    b.len() == 13 && b[10] == b'T' && b[..10].iter().all(u8::is_ascii_digit) && b[11..].iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
}
