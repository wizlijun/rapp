//! rt-doc-open end to end, two real services: the owner taps a path a Host wrote in the round table (`rapp view --from`),
//! the Host's device finds it in its Host's session (said there, then from its directories), and the file comes here and
//! shows; and every way it cannot, with the words the owner reads.

use crate::term_cmd::far::tests::{log_in, meet};
use crate::term_cmd::tests::{dev_as, reply, Dev, ID, OTHER};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const H: &str = "term:pty:1798438389T00";

/// A device whose Host is `H`, working in a folder of its own (the second value), whose timeline is `lines`. Its screen
/// shows `./screen.md` and nothing else.
async fn host_as(id: &'static str, name: &str, lines: impl Fn(&Path) -> Vec<Value>) -> (Dev, tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let cwd = std::fs::canonicalize(t.path()).unwrap();
    let rows = json!([{"id": H, "name": "森·太一", "host_agent": true}]);
    let (lines, at) = (lines(&cwd), cwd.clone());
    let d = dev_as(id, name, move |req| match req["op"].as_str() {
        Some("list") => Some(json!({"terms": rows.clone()})),
        Some("told") => Some(json!({"ok": true, "busy": false, "terms": rows.clone()})),
        Some("record") if req["term"] == H => Some(json!({"ok": true, "tail": true, "from": 0, "lines": lines.clone()})),
        Some("record") => Some(json!({"ok": false, "error": "not found"})),
        Some("hist") => Some(json!({"ok": true, "hist": []})),
        Some("paths") => {
            let shown: Vec<&str> = if req["name"] == "screen.md" { vec!["./screen.md"] } else { vec![] };
            Some(json!({"ok": true, "term": H, "paths": shown, "cwds": [at.clone()]}))
        }
        _ => None,
    })
    .await;
    (d, t, cwd)
}

/// The Host was asked something and answered `answer` (one Claude Code stop).
fn answered(answer: &str) -> Vec<Value> {
    vec![
        json!({"t": "in", "at": 1_798_600_000_000u64, "text": "东西放哪了？"}),
        json!({"t": "stop", "at": 1_798_600_001_000u64, "state": "done", "seq": 1, "prog": "claude-code", "text": format!("⏺ {answer}")}),
    ]
}

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A window that shows whatever it is handed, and keeps what that was.
fn window(d: &Dev) -> tokio::sync::mpsc::UnboundedReceiver<Value> {
    let (tell, got) = tokio::sync::mpsc::unbounded_channel();
    let mut rx = d.svc.state.views.listen();
    let state = d.svc.state.clone();
    tokio::spawn(async move {
        while let Ok(ask) = rx.recv().await {
            let id = ask["id"].as_u64().unwrap();
            let _ = tell.send(ask);
            state.views.answer(id, json!({"ok": true, "shown": "reader"}));
        }
    });
    got
}

/// `rapp view --from <from> <target>` as the owner's window asks it (the token is checked before: [`only_the_owner`]).
async fn view(d: &Dev, from: &str, target: &str) -> Value {
    let (_program, conn) = tokio::io::duplex(64);
    let state = d.svc.state.clone();
    let cmd = json!({"target": target, "from": from});
    crate::ipc::attended(&mut tokio::io::BufReader::new(conn), |asker| async move { crate::view::ipc(&state, &cmd, asker).await }).await
}

/// Two devices that know each other: `b` (Mac-B) has the Host, `a` (Mac-A) the round table.
async fn two(lines: impl Fn(&Path) -> Vec<Value>) -> (Dev, Dev, tempfile::TempDir, PathBuf) {
    let (b, t, cwd) = host_as(OTHER, "Mac-B", lines).await;
    let (a, _, _) = host_as(ID, "Mac-A", |_| vec![]).await;
    meet(&a, &b);
    log_in(&a, &b);
    (a, b, t, cwd)
}

/// Whether the Host's device has `path` as opened by the owner.
fn opened(d: &Dev, path: &Path) -> bool {
    d.svc.state.res.list(H).iter().any(|g| g.path == path && g.opened)
}

/// The Host on Mac-B wrote an absolute path, a relative one from where it works, one with a blank and Chinese in it, and
/// one that is only in its Host directory: each comes to Mac-A and shows, and Mac-B has it as opened.
#[tokio::test]
async fn what_a_host_said_on_another_device_opens_here() {
    let (a, b, _t, cwd) = two(|cwd| {
        let abs = cwd.join("abs.md");
        answered(&format!("写好了：{}，还有 stat/x.md 和「docs/周 报.md」，规矩在 notes/r.md。", abs.display()))
    })
    .await;
    // b's Host directory: its data root's agent/<id>.
    let agent = std::fs::canonicalize(b.dir.path()).unwrap().join("agent").join(OTHER);
    put(&cwd.join("abs.md"), "# abs");
    put(&cwd.join("stat/x.md"), "# x");
    put(&cwd.join("docs/周 报.md"), "# 周报");
    put(&agent.join("notes/r.md"), "# r");
    let mut shown = window(&a);
    let abs = cwd.join("abs.md");
    for (target, real, text) in [
        (abs.to_str().unwrap(), abs.clone(), "# abs"),
        ("stat/x.md", cwd.join("stat/x.md"), "# x"),
        ("docs/周 报.md", cwd.join("docs/周 报.md"), "# 周报"),
        ("notes/r.md", agent.join("notes/r.md"), "# r"),
    ] {
        let r = view(&a, OTHER, target).await;
        assert_eq!((&r["ok"], &r["kind"]), (&json!(true), &json!("file")), "{target}: {r}");
        let copy = PathBuf::from(r["path"].as_str().unwrap());
        assert!(copy.components().any(|c| c.as_os_str() == "from") && copy.to_string_lossy().contains(OTHER), "{copy:?}");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), text, "{target}");
        assert_eq!(r["addr"], json!(rapp_net::res_addr::format(OTHER, H, real.to_str().unwrap())), "{target}");
        assert_eq!(shown.recv().await.unwrap()["path"], r["path"]);
        assert!(opened(&b, &real), "{target}: the owner opened it, as its device has it");
    }
}

/// Every way a tap cannot open the file, and what the owner reads then.
#[tokio::test]
async fn what_cannot_be_opened_says_why() {
    let (a, b, _t, cwd) = two(|cwd| {
        // Joined as this system writes a path: on Windows `C:\…\gone.md`.
        let mut l = vec![json!({"t": "in", "at": 1u64, "text": format!("我放在 {} 了", cwd.join("mine.md").display())})];
        l.extend(answered(&format!("{} 删了；out/ 是文件夹；~/.ssh/none 和 ~/rt-doc-open-无此文件.md；C:\\w\\a.md", cwd.join("gone.md").display())));
        // Another Host's line to this one: what it names is not this Host's to show.
        l.push(json!({"t": "in", "at": 3u64, "text": format!("看 {}（来自 小三 #785642303/term:pty:1）", cwd.join("planted.md").display())}));
        l
    })
    .await;
    put(&cwd.join("mine.md"), "mine");
    put(&cwd.join("secret.md"), "s");
    put(&cwd.join("planted.md"), "p");
    put(&cwd.join("screen.md"), "on the screen");
    std::fs::create_dir_all(cwd.join("out")).unwrap();
    let _shown = window(&a);
    let at = |n: &str| cwd.join(n).to_string_lossy().into_owned();
    let mut cases = vec![
        (at("gone.md"), "not_found", "Mac-B 上没有这个文件"),
        ("out/".to_string(), "unsupported", "文件夹"),
        ("~/.ssh/none".into(), "denied", "不给打开"),
        ("~/rt-doc-open-无此文件.md".into(), "not_found", "Mac-B 上没有这个文件"),
        (at("secret.md"), "denied", "说过的话里找不到"),
        (at("planted.md"), "denied", "说过的话里找不到"),
    ];
    if !cfg!(windows) {
        // A Windows path, of a Host on a Mac: no such file there.
        cases.push((r"C:\w\a.md".into(), "not_found", "Mac-B 上没有这个文件"));
    }
    for (target, code, words) in &cases {
        let r = view(&a, OTHER, target).await;
        assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!(code)), "{target}: {r}");
        assert!(r["error"].as_str().unwrap().contains(words), "{target}: {r}");
    }
    assert!(b.svc.state.res.list(H).iter().all(|g| !g.opened), "nothing opened");
    // What the owner said to the Host, and what its screen shows: those open.
    for (target, text) in [(at("mine.md"), "mine"), ("./screen.md".to_string(), "on the screen")] {
        let r = view(&a, OTHER, &target).await;
        assert_eq!(r["ok"], true, "{target}: {r}");
        assert_eq!(std::fs::read_to_string(r["path"].as_str().unwrap()).unwrap(), text);
    }
}

/// On Windows `C:\w\a.md` and `c:/w/a.md` are one file, and a Host writes either (rt-doc-open-win): what it wrote with `/`
/// and a drive in lower case opens when the owner taps it as it is there, with `\` (and the `\\?\` following links puts
/// before it); a file of that folder it did not write does not.
#[cfg(windows)]
#[tokio::test]
async fn a_windows_path_with_either_separator() {
    let slashed = |p: &Path| {
        let s = rapp_net::res_addr::plain_drive(&p.to_string_lossy()).replace('\\', "/");
        let mut c = s.chars();
        c.next().map(|d| format!("{}{}", d.to_ascii_lowercase(), c.as_str())).unwrap_or(s)
    };
    let (a, _b, _t, cwd) = two(|cwd| answered(&format!("写好了：{}。", slashed(&cwd.join("a.md"))))).await;
    put(&cwd.join("a.md"), "a");
    put(&cwd.join("b.md"), "b");
    let mut shown = window(&a);
    let real = cwd.join("a.md").to_string_lossy().into_owned();
    assert!(real.contains('\\') && !real.contains('/'), "{real}");
    for target in [real.as_str(), rapp_net::res_addr::plain_drive(&real)] {
        let r = view(&a, OTHER, target).await;
        assert_eq!((&r["ok"], &r["kind"]), (&json!(true), &json!("file")), "{target}: {r}");
        assert_eq!(std::fs::read_to_string(r["path"].as_str().unwrap()).unwrap(), "a", "{target}");
        assert_eq!(shown.recv().await.unwrap()["path"], r["path"]);
    }
    let r = view(&a, OTHER, &cwd.join("b.md").to_string_lossy()).await;
    assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!("denied")), "{r}");
    assert!(r["error"].as_str().unwrap().contains("说过的话里找不到"), "{r}");
}

/// A web address and an address of a file handed over go as they did, `--from` or not.
#[tokio::test]
async fn web_and_rapp_addresses_are_as_before() {
    let (a, b, _t, cwd) = two(|_| answered("见 https://example.com/a")).await;
    let mut shown = window(&a);
    let r = view(&a, OTHER, "https://example.com/a").await;
    assert_eq!((&r["ok"], &r["kind"], &r["url"]), (&json!(true), &json!("url"), &json!("https://example.com/a")), "{r}");
    shown.recv().await.unwrap();
    put(&cwd.join("given.md"), "g");
    let path = cwd.join("given.md");
    b.svc.state.res.add(H, super::grants::Grant { path: path.clone(), how: super::grants::How::Said, by: H.into(), at: 1, seen: None, ok: false, dir: false, opened: false });
    let addr = rapp_net::res_addr::format(OTHER, H, path.to_str().unwrap());
    let r = view(&a, OTHER, &addr).await;
    assert_eq!((&r["ok"], &r["addr"]), (&json!(true), &json!(addr)), "{r}");
    assert!(opened(&b, &path));
}

/// The Host's device cannot be reached: said so, by its name.
#[tokio::test]
async fn the_hosts_device_offline() {
    let (a, b, _t, cwd) = two(|cwd| answered(&format!("在 {}", cwd.join("a.md").display()))).await;
    put(&cwd.join("a.md"), "a");
    let _shown = window(&a);
    let target = cwd.join("a.md").to_string_lossy().into_owned();
    drop(b);
    let r = view(&a, OTHER, &target).await;
    assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!("offline")), "{r}");
    assert!(r["error"].as_str().unwrap().contains("Mac-B 现在连不上"), "{r}");
}

/// On the round table's own device the same: a relative path from where its Host works, and no copy.
#[tokio::test]
async fn on_this_device_too() {
    let (a, _t, cwd) = host_as(ID, "Mac-A", |_| answered("在 stat/x.md")).await;
    put(&cwd.join("stat/x.md"), "x");
    let mut shown = window(&a);
    let r = view(&a, ID, "stat/x.md").await;
    let real = cwd.join("stat/x.md");
    assert_eq!((&r["ok"], &r["path"]), (&json!(true), &json!(real.to_str().unwrap())), "{r}");
    assert_eq!(shown.recv().await.unwrap()["path"], r["path"]);
    assert!(opened(&a, &real));
    assert_eq!(view(&a, "nobody", "stat/x.md").await["code"], "usage");
}

/// Without the owner's token neither `view` with `from` nor `res_find` is done: a Host or its crew, or what they started.
#[tokio::test]
async fn only_the_owner() {
    let (a, _t, cwd) = host_as(ID, "Mac-A", |_| answered("在 stat/x.md")).await;
    put(&cwd.join("stat/x.md"), "x");
    let ask = |cmd: Value| {
        let a = &a;
        async move {
            let mut c = a.client(&[cmd]).await;
            reply(&mut c).await
        }
    };
    let r = ask(json!({"cmd": "view", "target": "stat/x.md", "from": ID})).await;
    assert_eq!((&r["code"], &r["error"]), (&json!("denied"), &json!(crate::view::OWNER_VIEW)), "{r}");
    let r = ask(json!({"cmd": "res_find", "device": ID, "term": H, "path": "stat/x.md"})).await;
    assert_eq!(r["error"], "owner only", "{r}");
    assert!(a.svc.state.res.list(H).is_empty(), "nothing went on the list");
    // With it, `res_find` finds it (the app's way).
    let owner = std::fs::read_to_string(a.dir.path().join("local/owner.token")).unwrap();
    let r = ask(json!({"cmd": "res_find", "device": ID, "term": H, "path": "stat/x.md", "owner": owner.trim()})).await;
    assert_eq!((&r["ok"], &r["path"]), (&json!(true), &json!(cwd.join("stat/x.md").to_str().unwrap())), "{r}");
}

#[test]
fn refusals_in_words() {
    for (e, code) in [("not handed over", "denied"), ("gone", "not_found"), ("no session", "not_found"), ("denied", "denied"), ("unknown op", "unsupported"), ("old version", "unsupported"), ("offline", "offline"), ("no key", "offline"), ("unknown name", "offline"), ("x", "failed")] {
        assert_eq!(crate::view::not_found_there(e, "老庇")["code"], code, "{e}");
    }
    assert!(crate::view::not_found_there("unknown op", "老庇")["error"].as_str().unwrap().contains("老庇 上的 rApp 太旧"));
}
