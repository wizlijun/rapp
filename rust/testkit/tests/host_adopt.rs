#![cfg(target_os = "macos")]
//! Handing a terminal to the Host (adopt-term spec 2026-12-18, part 1) with the real `rapp-cli`, service and `rapp-term`, with
//! windows of the test's own (`common/window.rs`), as `risk_card.rs` does: a terminal of its own runs whatever the test puts
//! in its directory as `cmd.sh` (a command run in a terminal of rApp's), and the Host is the script of `host_component.rs`.

mod common;

use common::term_rig::opened_on;
use common::window::{script, Windows, ID, LONG};
use common::*;
use rapp_service::{HostOpts, Service, Waits};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

struct Rig {
    // Before the windows: dropped, it stops.
    svc: Service,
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
struct Ran {
    code: i32,
    out: String,
    err: String,
}

/// Every second counts as a minute of the settings.
fn host_opts() -> HostOpts {
    HostOpts {
        tick: Duration::from_millis(200),
        minute: 1,
        waits: Waits { open_failed: [1; 3], typed: 1, ran: 1, first_push: 1, others: 0, ..Waits::default() },
        desktop: || true,
        checks: false,
        home: None,
    }
}

/// The ids in \`terms\` of the answer \`r\`.
fn row_of(r: &Value, id: &str) -> Value {
    r["terms"].as_array().into_iter().flatten().find(|t| t["id"] == id).cloned().unwrap_or_else(|| panic!("no {id} in {r}"))
}

impl Rig {
    /// The device of \`windows\`; \`gated\`: with the gates on (\`trust.json\` opens \`open\` for the Host); \`host\`: with the Host
    /// component on, whose script stays idle after a line (\`still\`).
    async fn start(windows: Windows, gated: bool, open: &[&str], host: bool) -> Rig {
        let (root, at) = (windows.root.clone(), windows.root.display().to_string());
        // A shell in a directory with \`.bot\` in it is the bot.
        script(&root.join("bot.sh"), &format!("echo $$ >> '{at}/pids'\nwhile :; do\n  if [ -e cmd.sh ]; then mv cmd.sh run.sh; /bin/bash run.sh; fi\n  sleep 0.1\ndone\n"));
        for f in [".zshrc", ".bash_profile"] {
            let rc = root.join("home").join(f);
            let text = std::fs::read_to_string(&rc).unwrap();
            std::fs::write(&rc, format!("[ -e .bot ] && exec /bin/bash '{at}/bot.sh'\n{text}")).unwrap();
        }
        if gated {
            std::fs::write(root.join("gated"), "").unwrap();
            let local = root.join("gate-root/local");
            std::fs::create_dir_all(&local).unwrap();
            let open: Vec<Value> = open.iter().map(|k| json!({"kind": k, "since": 1, "device": "d"})).collect();
            std::fs::write(local.join("trust.json"), json!({"version": 1, "open": open}).to_string()).unwrap();
        }
        let opts = host.then(|| {
            std::fs::create_dir_all(root.join("agent").join(&windows.id)).unwrap();
            std::fs::write(root.join("still"), "").unwrap();
            script(
                &root.join("host.sh"),
                &format!(
                    "echo $$ >> '{at}/pids'\nsaid=\n\
                     while [ -t 0 ]; do\n\
                     want=idle\n[ -e '{at}/ask' ] && want=blocked:kind=permission\n\
                     [ \"$want\" = \"$said\" ] || printf '\\033]7501;state=%s\\007' \"$want\"\nsaid=$want\n\
                     [ -e '{at}/go.sh' ] && mv '{at}/go.sh' '{at}/going.sh' && /bin/bash '{at}/going.sh'\n\
                     if IFS= read -r -t 1 line; then\n\
                     printf '%s\\n' \"$line\" >> '{at}/got'\n\
                     [ -e '{at}/still' ] || {{ printf '\\033]7501;state=working\\007'; said=; }}\nfi\ndone\n"
                ),
            );
            let config = json!({"start": ["/bin/bash", root.join("host.sh"), "zqword"], "patrol": true});
            let v = json!({"version": 1, "components": {"host": {"on": true, "rev": 1, "config": config, "config_version": 2}}});
            std::fs::write(root.join("l/components.json"), v.to_string()).unwrap();
            HostOpts { home: Some(root.clone()), ..host_opts() }
        });
        let svc = windows.service(opts).await;
        Rig { svc, windows }
    }

    /// \`rapp <args>\` run by the test, in no terminal of rApp's.
    async fn rapp(&self, args: &[&str]) -> Ran {
        let mut c = tokio::process::Command::new(cli_bin());
        c.args(args).env("RAPP_LOCAL", self.home()).env_remove("RAPP_TERM").current_dir(&self.root);
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let o = tokio::time::timeout(LONG * 4, c.output()).await.expect("it ends").unwrap();
        let text = |b| String::from_utf8(b).unwrap();
        Ran { code: o.status.code().unwrap_or(-1), out: text(o.stdout), err: text(o.stderr) }
    }

    async fn ok(&self, args: &[&str]) -> String {
        let r = self.rapp(args).await;
        assert!(r.code == 0, "{args:?}: {r:?}");
        r.out
    }

    /// A new terminal \`name\`, a shell in \`dir\`; its id.
    async fn open(&self, name: &str, dir: &Path) -> String {
        opened_on(&self.id, &self.ok(&["term", "open", "--name", name, "--cwd", dir.to_str().unwrap()]).await)
    }

    /// The bot's terminal: a directory of its own, the shell there runs \`bot.sh\`.
    async fn bot(&self, name: &str) -> (String, PathBuf) {
        let dir = self.root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".bot"), "").unwrap();
        let id = self.open(name, &dir).await;
        (id, dir)
    }

    /// \`line\` run by the bot in \`dir\`, in a shell with this device's \`RAPP_LOCAL\` and \`$RAPP\` the command line.
    async fn in_card(&self, dir: &Path, line: &str) -> Ran {
        for f in ["out", "err", "code"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        let body = format!(
            "export RAPP_LOCAL='{}'\nexport RAPP='{}'\n{line} > out 2> err\necho $? > code.tmp\nmv code.tmp code\n",
            self.home().display(),
            cli_bin().display()
        );
        std::fs::write(dir.join("cmd.tmp"), body).unwrap();
        std::fs::rename(dir.join("cmd.tmp"), dir.join("cmd.sh")).unwrap();
        let end = Instant::now() + LONG * 3;
        while !dir.join("code").exists() {
            assert!(Instant::now() < end, "the bot never ran: {line}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
        Ran { code: read("code").trim().parse().unwrap_or(-1), out: read("out"), err: read("err") }
    }

    async fn ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.svc, &self.home(), cmd).await
    }

    /// The terminals as \`rapp term ls --json\` has them.
    async fn ls(&self) -> Value {
        self.ipc(json!({"cmd": "term_ls"})).await
    }

    /// As the phone: a device logged in with the device password.
    async fn phone(&self) -> quinn::Connection {
        let ep = b_endpoint();
        let (conn, r) = direct(&ep, a_addr(&self.svc), json!({"op": "auth", "password": PASSWORD, "name": "phone-b"})).await;
        assert_eq!(r["ok"], true, "{r}");
        // The endpoint goes with the connection.
        std::mem::forget(ep);
        conn
    }

    /// Waits until \`f\` holds of the row of \`id\`; that row.
    async fn until_row(&self, id: &str, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + LONG;
        loop {
            let ls = self.ls().await;
            if let Some(row) = ls["terms"].as_array().into_iter().flatten().find(|t| t["id"] == id) {
                if f(row) {
                    return row.clone();
                }
            }
            assert!(Instant::now() < end, "never {what}: {ls}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The Host's terminal, once it is there.
    async fn host(&self) -> String {
        let end = Instant::now() + LONG;
        loop {
            let ls = self.ls().await;
            if let Some(t) = ls["terms"].as_array().into_iter().flatten().find(|t| t["host_agent"] == true) {
                return t["id"].as_str().unwrap().into();
            }
            assert!(Instant::now() < end, "no Host: {ls}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// \`line\` run by the Host (\`go.sh\`); its exit code and what it said.
    async fn in_host(&self, line: &str) -> (i32, String) {
        let at = self.root.display();
        for f in ["go.out", "go.code"] {
            let _ = std::fs::remove_file(self.root.join(f));
        }
        let body = format!(
            "export RAPP_LOCAL='{}'\n{line} > '{at}/go.out' 2>&1\necho $? > '{at}/go.tmp'\nmv '{at}/go.tmp' '{at}/go.code'\n",
            self.home().display()
        );
        std::fs::write(self.root.join("go.sh"), body).unwrap();
        let end = Instant::now() + LONG * 3;
        while !self.root.join("go.code").exists() {
            assert!(Instant::now() < end, "the Host never ran: {line}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let read = |f: &str| std::fs::read_to_string(self.root.join(f)).unwrap_or_default();
        (read("go.code").trim().parse().unwrap_or(-1), read("go.out"))
    }
}


/// Spec §2.3: from the command line in no terminal, at once; `term ls`, `--json` and `host status` show it; who opened it stays;
/// again is no error; taken back at once; the Host itself cannot be handed over.
#[tokio::test]
async fn adopt_and_release_from_the_command_line_and_what_shows_it() {
    let r = Rig::start(Windows::new(), true, &[], true).await;
    let host = r.host().await;
    let mine = r.open("mine", &r.root).await;
    let out = r.ok(&["host", "adopt", "mine"]).await;
    eprintln!("adopt: rapp host adopt mine -> {out:?}");
    assert_eq!(out, "已交给 Host：mine\n");
    let row = r.until_row(&mine, "adopted", |t| t["adopted"] == true).await;
    assert!(row["by"].is_null(), "who opened it stays: {row}");
    let ls = r.ok(&["term", "ls"]).await;
    let line = ls.lines().find(|l| l.starts_with(&mine)).unwrap_or_default().to_string();
    eprintln!("adopt: rapp term ls: {line}");
    assert!(line.ends_with("\t接管"), "{ls}");
    let dir = r.root.join("agent").join(&r.id);
    let status = r.rapp(&["host", "status", "--json", "--dir", dir.to_str().unwrap()]).await;
    let v: Value = serde_json::from_str(status.out.trim()).unwrap_or_else(|_| panic!("{status:?}"));
    eprintln!("adopt: rapp host status --json adopted={}", v["adopted"]);
    assert_eq!((&v["adopted"][0]["id"], &v["adopted"][0]["name"], &v["adopted"][0]["alive"]), (&json!(mine), &json!("mine"), &json!(true)), "{v}");
    let text = r.ok(&["host", "status", "--dir", dir.to_str().unwrap()]).await;
    assert!(text.contains("接管的终端（东家交给你的，1 个）："), "{text}");
    assert_eq!(r.ok(&["host", "adopt", &mine]).await, format!("本来就交给 Host 了：{mine}\n"));
    let json_out = r.ok(&["host", "release", "mine", "--json"]).await;
    let v: Value = serde_json::from_str(json_out.trim()).unwrap();
    assert_eq!((&v["ok"], &v["adopted"], &v["changed"]), (&json!(true), &json!(false), &json!(true)), "{v}");
    r.until_row(&mine, "taken back", |t| t.get("adopted").is_none()).await;
    let no = r.rapp(&["host", "adopt", &host]).await;
    eprintln!("adopt: the Host itself -> {} {:?}", no.code, no.err);
    assert_eq!((no.code, no.err.trim()), (2, "不能交给 Host：这是 Host 自己"), "{no:?}");
}

/// Spec §2.3 (M4): from a terminal of rApp's, the owner's own, a card waits for the owner (exit 7); allowed on the phone, it
/// is handed over. From the Host's terminal the card says the Host wants it. The Host gives one back at once.
#[tokio::test]
async fn from_a_terminal_the_owner_allows_it_on_a_card() {
    let r = Rig::start(Windows::new(), true, &[], true).await;
    let _host = r.host().await;
    let (_boss, dir) = r.bot("boss").await;
    let mine = r.open("mine", &r.root).await;
    let waits = r.in_card(&dir, "\"$RAPP\" host adopt mine --hold 1").await;
    eprintln!("adopt: from the owner's terminal -> {} {:?} {:?}", waits.code, waits.out, waits.err);
    assert_eq!(waits.code, 7, "{waits:?}");
    assert!(format!("{}{}", waits.out, waits.err).contains("允许交"), "{waits:?}");
    let row = r.until_row(&mine, "the card", |t| t["card"]["allow"] == "允许交").await;
    assert!(row.get("adopted").is_none(), "not while it waits: {row}");
    assert_eq!(row["ps"]["ask"]["text"], "boss 想把「mine」交给 Host", "{row}");
    let phone = r.phone().await;
    let yes = req(&phone, json!({"op": "reply_term", "term": mine, "seq": row["ps"]["seq"], "keys": ["Rapp-Allow-Once"]})).await;
    assert_eq!(yes["ok"], true, "{yes}");
    r.until_row(&mine, "handed over once allowed", |t| t["adopted"] == true).await;
    // The Host asks for another: a card that says so.
    let theirs = r.open("theirs", &r.root).await;
    let cli = cli_bin().display().to_string();
    let (code, said) = r.in_host(&format!("'{cli}' host adopt theirs --hold 1")).await;
    eprintln!("adopt: the Host asks -> {code} {said:?}");
    assert_eq!(code, 7, "{said}");
    let row = r.until_row(&theirs, "the Host's card", |t| t["card"]["allow"] == "允许交").await;
    assert_eq!(row["ps"]["ask"]["text"], "Host 想要接管「theirs」", "{row}");
    // The Host gives one back.
    let (code, said) = r.in_host(&format!("'{cli}' host release mine")).await;
    eprintln!("adopt: the Host gives it back -> {code} {said:?}");
    assert_eq!((code, said.as_str()), (0, "已从 Host 收回：mine\n"));
    r.until_row(&mine, "given back", |t| t.get("adopted").is_none()).await;
}

/// Spec §2.2, §2.3: the app of a paired device hands over at once (`via: app`); said to be anything else, a card waits; a guest
/// is refused.
#[tokio::test]
async fn the_app_hands_over_at_once_and_a_guest_not_at_all() {
    let key = rapp_wire::Key::new_local();
    let r = Rig::start(Windows::of(ID, &json!({"key": key.to_string()})), true, &[], true).await;
    let _host = r.host().await;
    let mine = r.open("mine", &r.root).await;
    let other = r.open("other", &r.root).await;
    let phone = r.phone().await;
    let v = req(&phone, json!({"op": "adopt_term", "term": mine, "via": "app"})).await;
    eprintln!("adopt: the app -> {v}");
    assert_eq!((&v["ok"], &v["adopted"]), (&json!(true), &json!(true)), "{v}");
    let v = req(&phone, json!({"op": "adopt_term", "term": other, "via": "cli"})).await;
    eprintln!("adopt: not said to be the app -> {v}");
    assert_eq!(v["error"], "waiting", "{v}");
    r.until_row(&other, "the card", |t| t["card"]["allow"] == "允许交").await;
    let v = req(&phone, json!({"op": "adopt_term", "term": mine, "off": true, "via": "app"})).await;
    assert_eq!((&v["ok"], &v["adopted"]), (&json!(true), &json!(false)), "{v}");
    // A guest.
    let b = common::sharing::visitor();
    let conn = dial2(a_addr(&r.svc), &b.id).await;
    let mut pipe = hello_and_send_guest(&conn, &b.id, ID, &key, json!({"op": "adopt_term", "term": mine, "via": "app"})).await.unwrap();
    let g = rapp_net::line::read_json(&mut pipe).await.unwrap();
    eprintln!("adopt: a guest -> {g}");
    assert_eq!(g["error"], "only person", "{g}");
    assert!(r.until_row(&mine, "still not handed over", |_| true).await.get("adopted").is_none());
}
