#![cfg(any(target_os = "macos", target_os = "linux"))]
//! The lessons the Host used (spec 2026-12-13-rapp-host-lesson-used-design, its 验收 rows 1–8): the real `rapp-cli`,
//! service with the Host component, and `rapp-term`, with windows of the test's own. The Host is a small script; the
//! commands it would run are run here with its terminal's id in `RAPP_TERM`.

mod common;

use common::term_rig::{opened_on, Ran};
use common::window::{script, Windows, ID, LONG};
use common::*;
use rapp_service::{HostOpts, Service, Waits};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

const LESSONS: &str = "# 经验\n\n## 3 小弟一直在用 Sonnet\n派之前先看 MODELS.md。\n\n## 4 测试全过就收了\n收之前看一眼验收栏。\n";

struct Rig {
    svc: Service,
    windows: Windows,
    host: PathBuf,
}

impl Rig {
    async fn start() -> Rig {
        cli_bin();
        let windows = Windows::new();
        let (root, at) = (windows.root.clone(), windows.root.display());
        let host = root.join("hostdir");
        std::fs::create_dir_all(&host).unwrap();
        std::fs::write(host.join("rapp-host.json"), "{}").unwrap();
        std::fs::write(host.join("LESSONS.md"), LESSONS).unwrap();
        script(
            &root.join("host.sh"),
            &format!(
                "said=\nwhile [ -t 0 ]; do\n[ idle = \"$said\" ] || printf '\\033]7501;state=idle\\007'\nsaid=idle\n\
                 if IFS= read -r -t 1 line; then\nprintf '%s\\n' \"$line\" >> '{at}/got'\nsaid=\nfi\ndone\n"
            ),
        );
        let config = json!({"start": ["/bin/bash", root.join("host.sh")], "say": {"every_minutes": 60, "text": "巡检"}, "patrol": true, "dir": host});
        let saved = json!({"version": 1, "components": {"host": {"on": true, "rev": 1, "config": config, "config_version": 2}}});
        std::fs::write(root.join("l/components.json"), saved.to_string()).unwrap();
        let opts = HostOpts {
            tick: Duration::from_millis(200),
            minute: 1,
            waits: Waits { open_failed: [1; 3], typed: 1, ran: 1, first_push: 1, others: 0, ..Waits::default() },
            desktop: || true,
            checks: false,
            home: Some(root.clone()),
        };
        let svc = windows.service(Some(opts)).await;
        Rig { svc, windows, host }
    }

    /// `rapp <args>`, run in the terminal `me` or in none of rApp's. Each one is printed, for the record.
    async fn rapp(&self, me: Option<&str>, args: &[&str]) -> Ran {
        let mut c = tokio::process::Command::new(cli_bin());
        c.args(args).env("RAPP_LOCAL", self.windows.home()).env_remove("RAPP_TERM").env_remove("RAPP_HOST_DIR").current_dir(&self.windows.root);
        c.envs(me.map(|id| ("RAPP_TERM", id))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let o = tokio::time::timeout(LONG * 4, c.output()).await.expect("it ends").unwrap();
        let text = |b| String::from_utf8(b).unwrap();
        let r = Ran { code: o.status.code().unwrap_or(-1), out: text(o.stdout), err: text(o.stderr) };
        let who = me.map_or("（不在 rApp 终端里）".to_string(), |m| format!("RAPP_TERM={m}"));
        eprintln!("$ {who} rapp {}\n[退出码 {}]\n[stdout] {}[stderr] {}", args.join(" "), r.code, r.out, r.err);
        r
    }

    async fn open_by(&self, me: Option<&str>, name: &str) -> String {
        let r = self.rapp(me, &["term", "open", "--name", name]).await;
        assert_eq!(r.code, 0, "{r:?}");
        opened_on(ID, &r.out)
    }

    /// The rows of `term ls --json`.
    async fn rows(&self) -> Vec<Value> {
        let end = Instant::now() + LONG;
        loop {
            let r = self.rapp(None, &["term", "ls", "--json"]).await;
            let v: Value = serde_json::from_str(&r.out).unwrap_or_default();
            if r.code == 0 && v["busy"] != true {
                return v["terms"].as_array().cloned().unwrap_or_default();
            }
            assert!(Instant::now() < end, "ls: {r:?}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    async fn listed(&self, id: &str) -> bool {
        self.rows().await.iter().any(|r| r["id"] == id)
    }

    async fn until_gone(&self, id: &str) {
        let end = Instant::now() + LONG;
        while self.listed(id).await {
            assert!(Instant::now() < end, "{id} is still there");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// The Host's terminal, once it is marked.
    async fn host_term(&self) -> String {
        let end = Instant::now() + LONG * 3;
        loop {
            if let Some(r) = self.rows().await.into_iter().find(|r| r["host_agent"] == true) {
                // The service notes it just after the mark.
                tokio::time::sleep(Duration::from_millis(500)).await;
                return r["id"].as_str().unwrap().into();
            }
            assert!(Instant::now() < end, "the Host is never marked");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    fn used(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.host.join(".rapp-host/used.jsonl")).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn set(&self, file: &str, text: &str) {
        std::fs::write(self.host.join(file), text).unwrap();
    }
}

fn host_dir(r: &Rig) -> &Path {
    &r.host
}

#[tokio::test]
async fn the_host_says_which_lessons_it_used() {
    let r = Rig::start().await;
    let h = r.host_term().await;
    eprintln!("== Host 的终端：{h}；Host 目录：{}", host_dir(&r).display());

    eprintln!("== 1 Host 结束自己开的终端，不带 --used");
    let w = r.open_by(Some(&h), "w1").await;
    let ran = r.rapp(Some(&h), &["term", "end", &w]).await;
    assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{ran:?}");
    assert!(ran.err.contains("--used <序号,…>") && ran.err.contains("--used none") && ran.err.contains("3 小弟一直在用 Sonnet；4 测试全过就收了"), "{ran:?}");
    assert!(r.listed(&w).await, "the terminal stays");
    assert!(!r.host.join(".rapp-host/used.jsonl").exists());
    let ran = r.rapp(Some(&h), &["term", "end", &w, "--json"]).await;
    let v: Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!((ran.code, &v["error"], &v["lessons"][0]["n"]), (2, &json!("no used"), &json!(3)), "{ran:?}");
    assert!(r.listed(&w).await);

    eprintln!("== 2 带 --used none");
    let ran = r.rapp(Some(&h), &["term", "end", &w, "--used", "none"]).await;
    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "", ""));
    r.until_gone(&w).await;
    let used = r.used();
    eprintln!("used.jsonl: {used:?}");
    assert_eq!(used.len(), 1);
    assert_eq!((&used[0]["lessons"], &used[0]["term"], &used[0]["name"]), (&json!([]), &json!(w), &json!("w1")));

    eprintln!("== 3 带 --used 3,4");
    let w = r.open_by(Some(&h), "w2").await;
    let ran = r.rapp(Some(&h), &["term", "end", &w, "--used", "3,4"]).await;
    assert_eq!(ran.code, 0, "{ran:?}");
    r.until_gone(&w).await;
    let used = r.used();
    eprintln!("used.jsonl 第 2 行: {}", used[1]);
    assert_eq!(used.len(), 2);
    assert_eq!(used[1]["lessons"], json!([3, 4]));
    assert_eq!(used[1]["titles"], json!({"3": "小弟一直在用 Sonnet", "4": "测试全过就收了"}));

    eprintln!("== 4 带 --used 99");
    let w = r.open_by(Some(&h), "w3").await;
    let ran = r.rapp(Some(&h), &["term", "end", &w, "--used", "99"]).await;
    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert!(ran.err.contains("第 99 条") && ran.err.contains("3 小弟一直在用 Sonnet；4 测试全过就收了"), "{ran:?}");
    assert!(r.listed(&w).await);
    assert_eq!(r.used().len(), 2);
    r.rapp(Some(&h), &["term", "end", &w, "--used", "4"]).await;
    r.until_gone(&w).await;
    assert_eq!(r.used().len(), 3);

    eprintln!("== 5 经验文件是默认模板");
    r.set("LESSONS.md", include_str!("../../../integrations/host/docs/LESSONS.md"));
    let w = r.open_by(Some(&h), "w4").await;
    let ran = r.rapp(Some(&h), &["term", "end", &w]).await;
    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    r.until_gone(&w).await;
    assert_eq!(r.used().len(), 3);
    r.set("LESSONS.md", LESSONS);

    eprintln!("== 6 用户自己结束终端");
    let a = r.open_by(None, "person").await;
    let kid = r.open_by(Some(&a), "kid").await;
    let ran = r.rapp(Some(&a), &["term", "end", &kid]).await;
    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    r.until_gone(&kid).await;
    // In the app: not through `rapp term end` at all.
    let w = r.open_by(Some(&h), "w5").await;
    let (conn, auth) = direct(&b_endpoint(), a_addr(&r.svc), json!({"op": "auth", "password": PASSWORD})).await;
    assert_eq!(auth["ok"], true, "{auth}");
    let ended = req(&conn, json!({"op": "end_term", "term": w})).await;
    eprintln!("app 里结束 {w}：{ended}");
    r.until_gone(&w).await;
    assert_eq!(r.used().len(), 3);

    eprintln!("== 7 lessons.ask 是 false");
    r.set("rapp-host.json", r#"{"lessons": {"ask": false}}"#);
    let w = r.open_by(Some(&h), "w6").await;
    let ran = r.rapp(Some(&h), &["term", "end", &w]).await;
    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    r.until_gone(&w).await;
    assert_eq!(r.used().len(), 3);
    r.set("rapp-host.json", "{}");

    eprintln!("== 8 结束没成功");
    let kid = r.open_by(Some(&a), "kid2").await;
    let ran = r.rapp(Some(&h), &["term", "end", &kid, "--used", "3"]).await;
    assert_eq!(ran.code, 5, "not its own: {ran:?}");
    assert!(r.listed(&kid).await);
    let ran = r.rapp(Some(&h), &["term", "end", &format!("nosuch/{kid}"), "--used", "3"]).await;
    assert_eq!(ran.code, 3, "no such device: {ran:?}");
    assert_eq!(r.used().len(), 3);

    eprintln!("== rapp host lessons");
    let ran = r.rapp(None, &["host", "lessons", "--dir", r.host.to_str().unwrap()]).await;
    assert_eq!(ran.code, 0);
    assert!(ran.out.contains("一共收了 3 次活，1 次报了「没有」"), "{ran:?}");
}
