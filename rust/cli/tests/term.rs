//! `rapp term ls|open|send|read|wait|end|park|resume|hist|show` and `restore --forget` against a fake service IPC: what is asked, what is printed, the exit codes.

use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const ID: &str = "123456789";
/// Another device, called Mac-B here.
const OTHER: &str = "987654321";
const ME: &str = "term:pty:00000000000000aa";
const W: &str = "term:pty:00000000000000bb";
const SECRET: &str = "zqsecret";

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

/// Runs `rapp term <args>` in the terminal `ME`, in the directory `local`.
async fn rapp(local: &Path, args: &[&str]) -> Run {
    let run = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .arg("term")
        .args(args)
        .env("RAPP_LOCAL", local)
        .env("RAPP_TERM", ME)
        .env("TZ", "UTC0")
        .current_dir(local)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let o = tokio::time::timeout(Duration::from_secs(30), run).await.expect("it ends").unwrap();
    Run { code: o.status.code().unwrap_or(-1), stdout: String::from_utf8(o.stdout).unwrap(), stderr: String::from_utf8(o.stderr).unwrap() }
}

/// A service that answers the `n`th command (from 0) with the lines of `answer(n, cmd)`, then closes; after a `null` it
/// waits for the client to close. What it was asked, and "left" for a client that did not wait for its answer.
struct Fake {
    dir: tempfile::TempDir,
    asked: Arc<Mutex<Vec<Value>>>,
}

async fn fake(answer: impl Fn(usize, &Value) -> Vec<Value> + Send + Sync + 'static) -> Fake {
    let dir = tempfile::tempdir().unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(dir.path().join("ipc.token"), "tok\n").unwrap();
    std::fs::write(dir.path().join("ports.json"), json!({"ipc_port": l.local_addr().unwrap().port()}).to_string()).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            let (r, mut w) = tcp.into_split();
            let mut r = BufReader::new(r);
            let (mut token, mut cmd) = (String::new(), String::new());
            r.read_line(&mut token).await.unwrap();
            r.read_line(&mut cmd).await.unwrap();
            assert_eq!(token, "{\"token\":\"tok\"}\n");
            let cmd: Value = serde_json::from_str(&cmd).unwrap();
            let n = {
                let mut seen = seen.lock().unwrap();
                seen.push(cmd.clone());
                seen.len() - 1
            };
            if tokio::time::timeout(Duration::from_millis(100), r.read_u8()).await.is_ok() {
                seen.lock().unwrap().push(json!("left"));
            }
            for v in answer(n, &cmd) {
                if v.is_null() {
                    // Beside the next clients.
                    tokio::spawn(async move {
                        let _w = w;
                        let _ = r.read_u8().await;
                    });
                    break;
                }
                let _ = w.write_all(format!("{v}\n").as_bytes()).await;
            }
        }
    });
    Fake { dir, asked }
}

impl Fake {
    async fn rapp(&self, args: &[&str]) -> Run {
        rapp(self.dir.path(), args).await
    }

    fn asked(&self) -> Vec<Value> {
        self.asked.lock().unwrap().clone()
    }
}

/// The one JSON object on stdout.
fn object(r: &Run) -> Value {
    assert_eq!(r.stdout.lines().count(), 1, "{:?}", r.stdout);
    serde_json::from_str(&r.stdout).unwrap()
}

fn one_line(r: &Run) {
    assert!(r.stderr.ends_with('\n') && r.stderr.lines().count() == 1, "{:?}", r.stderr);
    assert!(!r.stderr.contains(SECRET) && !r.stdout.contains(SECRET), "{} {}", r.stderr, r.stdout);
}

fn list(rows: Value) -> Value {
    json!({"ok": true, "terms": rows, "hosts": []})
}

fn found(state: &str, seq: u64) -> Value {
    json!({"ok": true, "device": ID, "term": W, "name": "w", "st": {"state": state, "seq": seq}})
}

/// `v`, an answer, from the other device.
fn far(mut v: Value) -> Value {
    (v["device"], v["device_name"]) = (json!(OTHER), json!("Mac-B"));
    v
}

fn row(state: &str, seq: u64) -> Value {
    json!({"id": W, "name": "renamed", "st": {"state": state, "seq": seq}})
}

#[tokio::test]
async fn each_command_asks_and_prints() {
    let all = json!({"ok": true, "device": ID, "busy": false, "terms": [{"id": W, "name": "w"}]});
    let opened = json!({"ok": true, "device": ID, "term": W, "name": "w"});
    let sent = json!({"ok": true, "device": ID, "term": W, "seq": 7});
    let page = json!({"ok": true, "device": ID, "term": W, "st": null, "cols": 80, "rows": 24, "cx": 0, "cy": 1, "text": "a\n b", "cut": "c"});
    let ended = json!({"ok": true, "device": ID, "term": W});
    let resumed = json!({"ok": true, "device": ID, "term": W, "convo": "id"});
    let kept = json!({"ok": true, "device": ID, "term": W, "keep": true});
    for (args, reply, want, out) in [
        (&["ls"][..], &all, json!({"cmd": "term_ls", "device": null}), format!("{W}\tw\t-\t-\t-\t-\t-\t-\n")),
        (&["ls", "mini"], &all, json!({"cmd": "term_ls", "device": "mini"}), format!("{W}\tw\t-\t-\t-\t-\t-\t-\n")),
        (
            &["open"],
            &opened,
            json!({"cmd": "term_open_cmd", "device": null, "caller": ME, "name": null, "cwd": null, "cwd_here": ".", "argv": []}),
            format!("{ID}/{W}\n"),
        ),
        (
            &["open", "--on", "mini", "--name", "w", "--cwd", "sub", "--", "echo", SECRET],
            &opened,
            json!({
                "cmd": "term_open_cmd", "device": "mini", "caller": ME, "name": "w",
                "cwd": "sub", "cwd_here": "sub", "argv": ["echo", SECRET],
            }),
            format!("{ID}/{W}\n"),
        ),
        (
            &["send", "w", SECRET],
            &sent,
            json!({"cmd": "term_send", "device": null, "caller": ME, "term": "w", "text": SECRET, "enter": true, "keys": [], "answer": null}),
            "7\n".into(),
        ),
        (
            &["send", "mini/w", "", "--no-enter", "--keys", "Esc", "--answer", "6"],
            &sent,
            json!({"cmd": "term_send", "device": "mini", "caller": ME, "term": "w", "text": "", "enter": false, "keys": ["Esc"], "answer": 6}),
            "7\n".into(),
        ),
        (&["read", W, "--lines", "3"], &page, json!({"cmd": "term_read", "device": null, "term": W, "lines": 3}), "a\n b\n".into()),
        (&["end", "w"], &ended, json!({"cmd": "term_end", "device": null, "caller": ME, "term": "w"}), String::new()),
        (&["park", "w"], &ended, json!({"cmd": "term_park", "device": null, "caller": ME, "term": "w"}), format!("{ID}/{W}\n")),
        (
            &["park", "mini/w", "--force"],
            &ended,
            json!({"cmd": "term_park", "device": "mini", "caller": ME, "term": "w", "force": true}),
            format!("{ID}/{W}\n"),
        ),
        (&["resume", "w"], &resumed, json!({"cmd": "term_resume", "device": null, "caller": ME, "term": "w"}), format!("{ID}/{W}\nconvo=id\n")),
        (
            &["resume", "w", "--run"],
            &resumed,
            json!({"cmd": "term_resume", "device": null, "caller": ME, "term": "w", "run": true}),
            format!("{ID}/{W}\nconvo=id\n"),
        ),
        (
            &["open", "--keep", "--", "claude"],
            &opened,
            json!({"cmd": "term_open_cmd", "device": null, "caller": ME, "name": null, "cwd": null, "cwd_here": ".", "argv": ["claude"], "keep": true}),
            format!("{ID}/{W}\n"),
        ),
        (&["keep", "w"], &kept, json!({"cmd": "term_keep", "device": null, "caller": ME, "term": "w"}), format!("{ID}/{W}\n")),
        (&["keep", "mini/w", "--off"], &kept, json!({"cmd": "term_keep", "device": "mini", "caller": ME, "term": "w", "off": true}), format!("{ID}/{W}\n")),
        (
            &["open", "--no-pin", "--", "claude"],
            &opened,
            json!({"cmd": "term_open_cmd", "device": null, "caller": ME, "name": null, "cwd": null, "cwd_here": ".", "argv": ["claude"], "no_pin": true}),
            format!("{ID}/{W}\n"),
        ),
    ] {
        let reply = reply.clone();
        let again = reply.clone();
        let f = fake(move |_, _| vec![reply.clone()]).await;
        std::fs::create_dir(f.dir.path().join("sub")).unwrap();
        let r = f.rapp(args).await;
        assert_eq!((r.code, r.stdout, r.stderr), (0, out, String::new()), "{args:?}");
        // `--json` has the answer as it is.
        let r = f.rapp(&[&[args[0], "--json"], &args[1..]].concat()).await;
        assert_eq!((r.code, object(&r)), (0, again), "{args:?}");
        let mut asked = f.asked();
        for cmd in asked.iter_mut().filter(|c| c["cwd_here"].is_string()) {
            // From the directory it was run in.
            let cwd = Path::new(cmd["cwd_here"].as_str().unwrap()).to_path_buf();
            let rel = want["cwd_here"].as_str().unwrap();
            assert!(cwd.is_absolute());
            assert_eq!(cwd.canonicalize().unwrap(), f.dir.path().join(rel).canonicalize().unwrap());
            cmd["cwd_here"] = want["cwd_here"].clone();
        }
        assert_eq!(asked, [want.clone(), want], "{args:?}");
    }
}

#[tokio::test]
async fn open_sends_both_directories() {
    let f = fake(|_, _| vec![far(json!({"ok": true, "term": W, "name": "w"}))]).await;
    let dir = f.dir.path().canonicalize().unwrap();
    // It need not be there on this device.
    for args in [&["open", "--on", "mac-b"][..], &["open", "--on", "mac-b", "--cwd", "x"]] {
        let r = f.rapp(args).await;
        assert_eq!((r.code, r.stdout, r.stderr), (0, format!("{OTHER}/{W}\n"), String::new()), "{args:?}");
    }
    let asked = f.asked();
    let here = |n: usize| Path::new(asked[n]["cwd_here"].as_str().unwrap());
    assert_eq!((&asked[0]["cwd"], here(0).canonicalize().unwrap()), (&Value::Null, dir.clone()));
    assert_eq!((&asked[1]["cwd"], here(1).file_name().unwrap().to_str()), (&json!("x"), Some("x")));
    assert!(here(1).is_absolute());
    assert_eq!(here(1).parent().unwrap().canonicalize().unwrap(), dir);
}

#[tokio::test]
async fn nothing_to_print_is_a_dash_or_no_line() {
    let f = fake(|_, cmd| match cmd["cmd"] == "term_send" {
        true => vec![json!({"ok": true, "device": ID, "term": W, "seq": null})],
        false => vec![json!({"ok": true, "device": ID, "term": W, "text": ""})],
    })
    .await;
    assert_eq!(f.rapp(&["send", "w", "x"]).await.stdout, "-\n");
    assert_eq!(f.rapp(&["read", "w"]).await.stdout, "");
}

#[tokio::test]
async fn a_list_that_may_lack_one_says_so() {
    let f = fake(|_, _| vec![json!({"ok": true, "device": ID, "busy": true, "terms": [{"id": W, "name": "w"}]})]).await;
    let r = f.rapp(&["ls"]).await;
    one_line(&r);
    assert_eq!((r.code, r.stdout.lines().count()), (0, 1));
    let r = f.rapp(&["ls", "--json"]).await;
    assert_eq!((r.code, object(&r)["busy"].clone(), r.stderr.as_str()), (0, json!(true), ""));
    // None that answered: nothing is known, not "there are none".
    let f = fake(|_, _| vec![json!({"ok": true, "device": ID, "busy": true, "terms": []})]).await;
    let r = f.rapp(&["ls"]).await;
    one_line(&r);
    assert_eq!((r.code, r.stdout.as_str()), (3, ""));
    let r = f.rapp(&["ls", "--json"]).await;
    assert_eq!((r.code, object(&r)["error"].clone()), (3, json!("busy")));
    // One of another device says which.
    let f = fake(|n, _| {
        let terms = if n == 0 { json!([{"id": W, "name": "w"}]) } else { json!([]) };
        vec![far(json!({"ok": true, "busy": true, "terms": terms}))]
    })
    .await;
    for code in [0, 3] {
        let r = f.rapp(&["ls", "mac-b"]).await;
        one_line(&r);
        assert!(r.code == code && r.stderr.starts_with("Mac-B："), "{} {}", r.code, r.stderr);
    }
    let f = fake(|_, _| vec![json!({"ok": true, "device": ID, "busy": false, "terms": []})]).await;
    let r = f.rapp(&["ls"]).await;
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "", ""));
}

#[tokio::test]
async fn a_failure_is_one_line_and_one_object() {
    for (args, reply, code, n) in [
        (&["ls"][..], json!({"ok": false, "error": "unknown cmd"}), "unknown cmd", 3),
        (&["open", "--", SECRET], json!({"ok": false, "error": "left open", "term": W, "device": ID}), "left open", 3),
        (&["send", "w", SECRET], json!({"ok": false, "error": "ambiguous", "ids": [ME, W], "device": ID}), "ambiguous", 1),
        (&["send", "w", SECRET], json!({"ok": false, "error": "asking", "term": W, "device": ID}), "asking", 4),
        (&["read", "w"], json!({"ok": false, "error": "not found", "device": ID}), "not found", 1),
        (&["wait", "w"], json!({"ok": false, "error": "not found", "device": ID}), "not found", 1),
        (&["end", "w"], json!({"ok": false, "error": "not own", "term": W, "device": ID}), "not own", 5),
        (&["end", "w"], json!({"ok": false, "error": "a\nb"}), "failed", 3),
        (&["read", "mac-b/w"], far(json!({"ok": false, "error": "offline"})), "offline", 3),
        (&["open", "--on", "mac-b", "--", SECRET], far(json!({"ok": false, "error": "old device"})), "old device", 3),
        (&["park", "w"], json!({"ok": false, "error": "busy", "term": W, "device": ID}), "busy", 3),
        (&["resume", "w"], json!({"ok": false, "error": "live", "term": W, "device": ID}), "live", 3),
        (&["resume", "w"], json!({"ok": false, "error": "not own", "term": W, "device": ID}), "not own", 5),
        (&["park", "mac-b/w"], far(json!({"ok": false, "error": "old device"})), "old device", 3),
    ] {
        let (ids, name) = (reply["ids"].clone(), reply["device_name"].clone());
        let f = fake(move |_, _| vec![reply.clone()]).await;
        let r = f.rapp(args).await;
        one_line(&r);
        assert_eq!((r.code, r.stdout.as_str()), (n, ""), "{args:?}");
        let j = f.rapp(&[&[args[0], "--json"], &args[1..]].concat()).await;
        one_line(&j);
        let v = object(&j);
        assert_eq!((j.code, &v["ok"], &v["error"], &v["ids"]), (n, &json!(false), &json!(code), &ids), "{args:?}");
        assert_eq!((v["message"].as_str(), &j.stderr), (Some(r.stderr.trim_end()), &r.stderr));
        assert_eq!((&v["device_name"], r.stderr.starts_with("Mac-B：")), (&name, !name.is_null()), "{args:?}");
    }
}

#[tokio::test]
async fn bad_usage_is_one_line_without_the_usage() {
    let dir = tempfile::tempdir().unwrap();
    for args in [&["send", "w"][..], &["send", "w", "echo", SECRET], &["open", SECRET], &["wait", "w", "--after", "x"], &["end"]] {
        let r = rapp(dir.path(), args).await;
        one_line(&r);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""), "{args:?}");
        let r = rapp(dir.path(), &[args, &["--json"]].concat()).await;
        one_line(&r);
        assert_eq!((r.code, object(&r)["error"].clone()), (2, json!("usage")), "{args:?}");
    }
    // Behind `--` it is the text's.
    let r = rapp(dir.path(), &["send", "--", "--json"]).await;
    assert_eq!((r.code, r.stdout.as_str()), (2, ""));
    // `restore` as ever.
    let r = rapp(dir.path(), &["restore", "--bogus"]).await;
    assert!(r.code == 2 && r.stderr.lines().count() > 5);
}

#[tokio::test]
async fn text_of_3001_bytes_is_refused_before_the_service() {
    let f = fake(|_, _| vec![json!({"ok": true, "device": ID, "term": W, "seq": 1})]).await;
    for long in ["x".repeat(3001), "中".repeat(1001)] {
        let r = f.rapp(&["send", "w", &long, "--json"]).await;
        assert_eq!((r.code, object(&r)["error"].clone()), (2, json!("too long")));
        assert!(r.stderr.len() < 300);
    }
    assert_eq!(f.asked(), Vec::<Value>::new());
    assert_eq!(f.rapp(&["send", "w", &"中".repeat(1000)]).await.code, 0);
}

#[tokio::test]
async fn no_service_is_exit_3() {
    let dir = tempfile::tempdir().unwrap();
    for args in [&["ls"][..], &["open"], &["send", "w", SECRET], &["read", "w"], &["wait", "w"], &["end", "w"], &["hist"], &["show", "w"]] {
        let r = rapp(dir.path(), &[args, &["--json"]].concat()).await;
        one_line(&r);
        assert_eq!((r.code, object(&r)["error"].clone()), (3, json!("not_running")), "{args:?}");
    }
}

#[tokio::test]
async fn a_service_that_goes_without_an_answer_leaves_it_open() {
    let f = fake(|_, _| vec![]).await;
    for (args, code) in [(&["ls"][..], "busy"), (&["open"], "unsure"), (&["send", "w", SECRET], "unsure"), (&["end", "w"], "unsure"), (&["hist"], "busy"), (&["show", "w"], "busy")] {
        let r = f.rapp(&[args, &["--json"]].concat()).await;
        one_line(&r);
        assert_eq!((r.code, object(&r)["error"].clone()), (3, json!(code)), "{args:?}");
    }
}

/// Else its hint leads to the list of this device, where nothing was opened, and that to a second one.
#[tokio::test]
async fn without_an_answer_the_device_typed_is_named() {
    let f = fake(|_, _| vec![]).await;
    for (args, code, line) in [
        (&["ls", "mini"][..], "busy", "mini：有终端没有回应，等一会再试\n"),
        (&["open", "--on", "mini", "--", SECRET], "unsure", "mini：没有等到回应，终端可能已经开了；先用 rapp term ls mini 看，再决定要不要重开\n"),
        (&["send", "mini/w", SECRET], "unsure", "mini：没有等到回应，文字可能已经送到；先用 rapp term read 看，再决定要不要重送\n"),
        (&["wait", "mini/w", "--timeout", "1"], "busy", "mini：有终端没有回应，等一会再试\n"),
        (&["end", "mini/w"], "unsure", "mini：没有等到回应，终端可能已经结束，也可能过一会才结束；用 rapp term ls mini 看，还在就再结束一次\n"),
    ] {
        let r = f.rapp(&[&[args[0], "--json"], &args[1..]].concat()).await;
        one_line(&r);
        assert_eq!((r.code, r.stderr.as_str()), (3, line), "{args:?}");
        assert_eq!((object(&r)["error"].clone(), object(&r)["device"].clone()), (json!(code), json!("mini")), "{args:?}");
    }
    let dir = tempfile::tempdir().unwrap();
    for args in [&["ls", "mini"][..], &["open", "--on", "mini"], &["wait", "mini/w"], &["end", "mini/w"]] {
        let r = rapp(dir.path(), args).await;
        assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (3, "", "没有问到 mini；本机的 rApp 服务没有在运行\n"), "{args:?}");
    }
}

#[tokio::test]
async fn wait_follows_the_one_terminal() {
    // The name is looked up once; another terminal has it later.
    let other = json!({"id": ME, "name": "w", "st": {"state": "done", "seq": 99}});
    let f = fake(move |_, cmd| match cmd["cmd"] == "term_find" {
        true => vec![found("idle", 5)],
        false => vec![list(json!([other, row("working", 6)])), list(json!([other, row("done", 7)])), Value::Null],
    })
    .await;
    let r = f.rapp(&["wait", "w", "--after", "5"]).await;
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "done\n", ""));
    assert_eq!(f.asked(), [json!({"cmd": "term_find", "device": null, "term": "w"}), json!({"cmd": "term_watch", "device": ID})]);
    let r = f.rapp(&["wait", "w", "--after", "5", "--json"]).await;
    assert_eq!((r.code, object(&r)), (0, json!({"ok": true, "device": ID, "term": W, "state": "done", "seq": 7})));
}

#[tokio::test]
async fn wait_gives_up_in_time() {
    let f = fake(|_, cmd| match cmd["cmd"] == "term_find" {
        true => vec![found("working", 5)],
        false => vec![list(json!([row("working", 5)])), Value::Null],
    })
    .await;
    let r = f.rapp(&["wait", "w", "--timeout", "1"]).await;
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "working\n", ""));
}

#[tokio::test]
async fn wait_connects_again() {
    let f = fake(|n, cmd| match (n, cmd["cmd"] == "term_find") {
        (_, true) => vec![found("working", 5)],
        (1, _) => vec![list(json!([row("working", 5)]))],
        (2, _) => vec![json!({"ok": false, "error": "the terminal worker ended the watch"})],
        _ => vec![list(json!([row("error", 6)])), Value::Null],
    })
    .await;
    let r = f.rapp(&["wait", "w", "--after", "5"]).await;
    assert_eq!((r.code, r.stdout.as_str(), f.asked().len()), (0, "error\n", 4), "{}", r.stderr);
}

#[tokio::test]
async fn wait_looks_again_before_it_says_stopped() {
    // The list is behind: idle, all the while.
    let f = fake(|n, cmd| match (n, cmd["cmd"] == "term_find") {
        (0, _) => vec![found("idle", 5)],
        (_, false) => vec![list(json!([row("idle", 5)])), Value::Null],
        (2, _) => vec![json!({"ok": false, "error": "busy", "device": ID})],
        (3, _) => vec![found("working", 6)],
        _ => vec![found("done", 7)],
    })
    .await;
    let r = f.rapp(&["wait", "w", "--json"]).await;
    assert_eq!((r.code, object(&r)["state"].clone(), object(&r)["seq"].clone()), (0, json!("done"), json!(7)));
    let asked = f.asked();
    assert_eq!(asked.len(), 5, "{asked:?}");
    assert!(asked[2..].iter().all(|c| *c == json!({"cmd": "term_find", "device": ID, "term": W})), "{asked:?}");
}

#[tokio::test]
async fn wait_stays_on_its_device() {
    // Not reached once, then there again.
    let f = fake(|n, cmd| match (n, cmd["cmd"] == "term_find") {
        (0, _) => vec![far(found("idle", 5))],
        (_, false) => vec![list(json!([row("idle", 5)])), Value::Null],
        (2, _) => vec![far(json!({"ok": false, "error": "offline"}))],
        (3, _) => vec![far(found("working", 6))],
        _ => vec![far(found("done", 7))],
    })
    .await;
    let r = f.rapp(&["wait", "mac-b/w", "--json"]).await;
    assert_eq!((r.code, object(&r)), (0, far(json!({"ok": true, "term": W, "state": "done", "seq": 7}))), "{}", r.stderr);
    let again = json!({"cmd": "term_find", "device": OTHER, "term": W});
    assert_eq!(
        f.asked(),
        [
            json!({"cmd": "term_find", "device": "mac-b", "term": "w"}),
            json!({"cmd": "term_watch", "device": OTHER}),
            again.clone(),
            again.clone(),
            again,
        ]
    );
}

/// Whatever was seen before: neither `working` nor `gone`.
#[tokio::test]
async fn a_device_still_cut_off_at_the_timeout_is_offline() {
    let offline = || json!({"ok": false, "error": "offline"});
    // The list breaks off and stays away, and so does the device.
    let lists = fake(move |n, cmd| match (n, cmd["cmd"] == "term_find") {
        (0, _) => vec![far(found("working", 5))],
        (_, true) => vec![far(offline())],
        (1, _) => vec![list(json!([row("working", 5)])), offline()],
        _ => vec![offline()],
    })
    .await;
    // The second lookup is refused, or gets no answer.
    let lookups = |refused: bool| {
        fake(move |n, cmd| match (n, cmd["cmd"] == "term_find") {
            (0, _) => vec![far(found("idle", 5))],
            (_, false) => vec![list(json!([row("idle", 5)])), Value::Null],
            _ if refused => vec![far(offline())],
            _ => vec![Value::Null],
        })
    };
    for f in [lists, lookups(true).await, lookups(false).await] {
        let r = f.rapp(&["wait", "mac-b/w", "--timeout", "1"]).await;
        assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (3, "", "Mac-B：连不上，什么都没做\n"), "{:?}", f.asked());
    }
}

/// Each try may ask the relay. One that is back since the last is not missed.
#[tokio::test]
async fn another_device_is_not_asked_for_its_lists_all_the_time() {
    let f = fake(|n, cmd| match (n, cmd["cmd"] == "term_find") {
        (0, _) => vec![far(found("working", 5))],
        (_, true) => vec![far(found("done", 6))],
        _ => vec![json!({"ok": false, "error": "offline"})],
    })
    .await;
    let start = std::time::Instant::now();
    let r = f.rapp(&["wait", "mac-b/w", "--timeout", "6"]).await;
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "done\n", ""), "{:?}", f.asked());
    assert!(start.elapsed() >= Duration::from_secs(6), "{:?}", start.elapsed());
    // At once, then after 0.5 s, 1 s and 2 s; the next would be after the end.
    let asked = f.asked();
    let lists = asked.iter().filter(|c| c["cmd"] == "term_watch").count();
    assert!((2..=4).contains(&lists) && asked.len() == lists + 2, "{asked:?}");
    assert_eq!(asked.last(), Some(&json!({"cmd": "term_find", "device": OTHER, "term": W})));
}

/// The network is gone and nobody has noticed: the list stays open, or is still to come, and says nothing.
#[tokio::test]
async fn a_silent_cut_is_not_working() {
    let cases = [("working", "-", true), ("working", "-", false), ("idle", "5", true)];
    let runs = cases.map(|(state, after, listed)| {
        tokio::spawn(async move {
            let f = fake(move |n, cmd| match (n, cmd["cmd"] == "term_find") {
                (0, _) => vec![far(found(state, 5))],
                (_, false) if listed => vec![list(json!([row(state, 5)])), Value::Null],
                _ => vec![Value::Null],
            })
            .await;
            let start = std::time::Instant::now();
            let r = f.rapp(&["wait", "mac-b/w", "--after", after, "--timeout", "1"]).await;
            assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (3, "", "Mac-B：连不上，什么都没做\n"), "{state} {listed}");
            assert!(start.elapsed() < Duration::from_secs(15), "{:?}", start.elapsed());
            let asked = f.asked();
            assert_eq!((asked.len(), &asked[2]), (3, &json!({"cmd": "term_find", "device": OTHER, "term": W})), "{asked:?}");
        })
    });
    for run in runs {
        run.await.unwrap();
    }
}

#[tokio::test]
async fn a_slow_device_is_asked_once_more_after_the_timeout() {
    for (state, seq) in [("working", 5), ("done", 6)] {
        let f = fake(move |n, cmd| match (n, cmd["cmd"] == "term_find") {
            (0, _) => vec![far(found("working", 5))],
            (_, false) => vec![list(json!([row("working", 5)])), Value::Null],
            _ => {
                // Longer than a terminal here would have.
                std::thread::sleep(Duration::from_secs(1));
                vec![far(found(state, seq))]
            }
        })
        .await;
        let r = f.rapp(&["wait", "mac-b/w", "--timeout", "1"]).await;
        assert_eq!((r.code, r.stdout, r.stderr), (0, format!("{state}\n"), String::new()));
        assert_eq!(f.asked().len(), 3, "{:?}", f.asked());
    }
}

#[tokio::test]
async fn an_id_that_is_no_more_is_gone() {
    let f = fake(|_, _| vec![json!({"ok": false, "error": "not found", "device": ID})]).await;
    for at in [W.to_string(), format!("{ID}/{W}")] {
        let r = f.rapp(&["wait", &at]).await;
        one_line(&r);
        assert_eq!((r.code, r.stdout.as_str()), (1, "gone\n"), "{at}");
        let r = f.rapp(&["wait", &at, "--json"]).await;
        one_line(&r);
        assert_eq!((r.code, object(&r)["error"].clone(), object(&r)["term"].clone()), (1, json!("gone"), json!(W)), "{at}");
    }
    let r = f.rapp(&["wait", "w"]).await;
    assert_eq!((r.code, r.stdout.as_str()), (1, ""));
}

#[tokio::test]
async fn a_list_that_is_slow_to_come_is_no_failure() {
    for (state, args, want) in [
        ("working", &["wait", "w", "--timeout", "1"][..], "working\n"),
        ("idle", &["wait", "w", "--timeout", "1", "--after", "5"], "working\n"),
        // It never began: what it is now.
        ("idle", &["wait", "w", "--timeout", "1"], "idle\n"),
    ] {
        let f = fake(move |_, cmd| if cmd["cmd"] == "term_find" { vec![found(state, 5)] } else { vec![Value::Null] }).await;
        let r = f.rapp(args).await;
        assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, want, ""), "{args:?}");
    }
}

#[tokio::test]
async fn the_first_lookup_is_tried_again_until_the_timeout() {
    let busy = || vec![json!({"ok": false, "error": "busy", "device": ID})];
    let f = fake(move |n, _| if n < 2 { busy() } else { vec![found("done", 7)] }).await;
    let r = f.rapp(&["wait", "w", "--after", "5"]).await;
    assert_eq!((r.code, r.stdout.as_str(), f.asked().len()), (0, "done\n", 3), "{}", r.stderr);
    for silent in [false, true] {
        let f = fake(move |_, _| if silent { vec![Value::Null] } else { busy() }).await;
        let start = std::time::Instant::now();
        let r = f.rapp(&["wait", "w", "--timeout", "1", "--json"]).await;
        one_line(&r);
        assert_eq!((r.code, object(&r)["error"].clone()), (3, json!("busy")));
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    }
}

/// Silent since it was last seen, not from the start: it may work still.
#[tokio::test]
async fn busy_after_a_state_was_seen_is_working() {
    for state in ["working", "idle"] {
        let f = fake(move |n, cmd| match (n, cmd["cmd"] == "term_find") {
            (0, _) => vec![found(state, 5)],
            (_, false) => vec![list(json!([])), Value::Null],
            _ => vec![json!({"ok": false, "error": "busy", "device": ID})],
        })
        .await;
        let r = f.rapp(&["wait", "w", "--timeout", "1"]).await;
        assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "working\n", ""), "{state}");
        assert!(f.asked().len() > 2);
    }
}

#[tokio::test]
async fn wait_without_the_list_knows_nothing() {
    let f = fake(|_, cmd| match cmd["cmd"] == "term_find" {
        true => vec![found("idle", 5)],
        false => vec![],
    })
    .await;
    let r = f.rapp(&["wait", "w", "--timeout", "1", "--json"]).await;
    one_line(&r);
    assert_eq!((r.code, object(&r)["ok"].clone()), (3, json!(false)));
}

#[tokio::test]
async fn a_terminal_off_the_list_is_looked_up() {
    // Busy, there after all, then gone.
    let f = fake(|n, cmd| match (n, cmd["cmd"] == "term_find") {
        (0, _) => vec![found("working", 5)],
        (_, false) => vec![list(json!([])), Value::Null],
        (2, _) => vec![json!({"ok": false, "error": "busy", "device": ID})],
        (3, _) => vec![found("working", 5)],
        _ => vec![json!({"ok": false, "error": "not found", "device": ID})],
    })
    .await;
    let r = f.rapp(&["wait", "w"]).await;
    one_line(&r);
    assert_eq!((r.code, r.stdout.as_str()), (1, "gone\n"));
    let asked = f.asked();
    assert_eq!(asked.len(), 5, "{asked:?}");
    assert!(asked[2..].iter().all(|c| *c == json!({"cmd": "term_find", "device": ID, "term": W})), "{asked:?}");
    let r = fake(|n, cmd| match (n, cmd["cmd"] == "term_find") {
        (0, _) => vec![found("working", 5)],
        (_, false) => vec![list(json!([])), Value::Null],
        _ => vec![json!({"ok": false, "error": "not found", "device": ID})],
    })
    .await
    .rapp(&["wait", "w", "--json"])
    .await;
    assert_eq!((r.code, object(&r)["error"].clone()), (1, json!("gone")));
}

const N: &str = "1796734500T00";
const N_ID: &str = "term:pty:1796734500T00";

/// The second 1796734500 and `more`, under a minute, as the commands print it.
fn time(more: u64) -> String {
    format!("2026-12-08 12:55:{more:02}{}", if cfg!(unix) { "" } else { " UTC" })
}

#[tokio::test]
async fn hist_has_six_columns_whatever_is_in_them() {
    let at = 1_796_734_500u64;
    let by = json!({"dev": ID, "term": ME, "name": "boss"});
    let hist = json!({"ok": true, "device": ID, "hist": [
        {"key": N, "name": "w", "started": 1, "saved": 2, "prog": "claude", "first": "修崩溃", "by": by, "end": {"how": "ended", "at": at, "state": "done", "by": by}},
        {"key": "00000000000000bb", "name": "a\tb\n\u{1b}[31mc\u{9b}2J", "started": 1, "saved": 2, "first": "x\ty\r\nz\u{7}", "end": {"how": "sig\tnal", "at": at + 1}},
        {"key": "1796734500T01", "name": "", "started": 1, "saved": at + 2},
    ]});
    let reply = hist.clone();
    let f = fake(move |_, _| vec![reply.clone()]).await;
    let r = f.rapp(&["hist"]).await;
    let want = [
        format!("{N}\tw\tended\tdone\t{}\t修崩溃\n", time(0)),
        format!("00000000000000bb\tab[31mc2J\tsignal\t-\t{}\txyz\n", time(1)),
        // Cut off: when it was last heard of.
        format!("1796734500T01\t-\t-\t-\t{}\t-\n", time(2)),
    ];
    assert_eq!((r.code, r.stdout), (0, want.concat()));
    assert_eq!(r.stderr.is_empty(), cfg!(not(windows)), "{}", r.stderr);
    let r = f.rapp(&["hist", "mini", "--json"]).await;
    assert_eq!((r.code, object(&r), r.stderr.as_str()), (0, hist, ""));
    assert!(!r.stdout.trim_end().contains(char::is_control), "{:?}", r.stdout);
    assert_eq!(f.asked(), [json!({"cmd": "term_hist", "device": null}), json!({"cmd": "term_hist", "device": "mini"})]);
    let none = fake(|_, _| vec![json!({"ok": true, "device": ID, "hist": []})]).await.rapp(&["hist"]).await;
    assert_eq!((none.code, none.stdout.as_str()), (0, ""));
}

/// An answer to `term_show`.
fn record(snap: Value, live: bool, lines: Value, next: Option<u64>) -> Value {
    json!({"ok": true, "device": ID, "term": N_ID, "live": live, "snap": snap, "lines": lines, "next": next})
}

#[tokio::test]
async fn show_prints_one_line_for_each_thing() {
    let at = 1_796_734_500u64;
    let by = json!({"dev": ID, "term": ME, "name": "boss"});
    let lines = json!([
        {"t": "open", "at": at, "by": by},
        {"t": "resume", "at": at},
        {"t": "resume", "at": at, "by": by, "convo": "id", "cmd": "env X=1 claude --model haiku"},
        {"t": "in", "at": at + 1, "src": "text", "text": "a\tb\nc\u{1b}]0;x\u{7}", "cut": true},
        {"t": "in", "at": at + 1, "src": "cmd"},
        {"t": "in", "at": at + 1, "src": "keys"},
        {"t": "prog", "at": at + 2, "prog": "claude"},
        {"t": "stop", "at": at + 3, "state": "blocked", "kind": "question", "seq": 3, "prog": "claude", "text": "one\u{1b}[2J\n\n  two\u{9b}1m"},
        {"t": "stop", "at": at + 4, "state": "done", "seq": 4, "text": "", "cut": true},
        {"t": "lost", "at": at + 5, "n": 7},
        {"t": "full", "at": at + 5},
        {"t": "later\u{1b}", "at": at + 5},
        {"t": "end", "at": at + 6, "how": "ended", "by": by},
    ]);
    let t = time;
    let timeline = [
        format!("{} open {ID}/{ME}(boss)\n", t(0)),
        format!("{} resume -\n", t(0)),
        format!("{} resume {ID}/{ME}(boss) convo=id env X=1 claude --model haiku\n", t(0)),
        format!("{} in text a b c]0;x（截断）\n", t(1)),
        format!("{} in cmd -\n", t(1)),
        format!("{} in keys -\n", t(1)),
        format!("{} prog claude\n", t(2)),
        format!("{} stop blocked question claude\n    one[2J\n    \n      two1m\n", t(3)),
        format!("{} stop done - -（截断）\n", t(4)),
        format!("{} lost 7\n", t(5)),
        format!("{} full\n", t(5)),
        format!("{} later\n", t(5)),
        format!("{} end ended {ID}/{ME}(boss)\n", t(6)),
    ]
    .concat();
    let snap = json!({"key": N, "name": "w\n", "cwd": "/a\tb", "first": "修崩溃", "saved": at + 7, "end": {"how": "ended", "at": at + 6, "state": "done", "by": by}});
    let cut = json!({"key": N, "name": "w", "saved": at + 7});
    let last = format!("ended，{}，状态 done，由 {ID}/{ME}(boss) 结束", t(6));
    for (snap, live, lines, want) in [
        (&snap, false, &lines, format!("编号：{N}\n名字：w\n目录：/ab\n起因：修崩溃\n结束：{last}\n\n{timeline}")),
        (&cut, false, &json!([]), format!("编号：{N}\n名字：w\n目录：-\n起因：-\n结束：断掉了，最后一次记下是 {}\n\n（没有时间线）\n", t(7))),
        (&cut, true, &json!([]), format!("编号：{N}\n名字：w\n目录：-\n起因：-\n结束：还开着\n\n（没有时间线）\n")),
    ] {
        let reply = record(snap.clone(), live, lines.clone(), None);
        let mut whole = reply.clone();
        let f = fake(move |_, _| vec![reply.clone()]).await;
        let r = f.rapp(&["show", "mini/w"]).await;
        assert_eq!((r.code, r.stdout, r.stderr), (0, want, String::new()));
        assert_eq!(f.asked(), [json!({"cmd": "term_show", "device": "mini", "term": "w"})]);
        let r = f.rapp(&["show", "w", "--json"]).await;
        whole.as_object_mut().unwrap().remove("next");
        assert_eq!((r.code, object(&r)), (0, whole));
        assert!(!r.stdout.trim_end().contains(char::is_control), "{:?}", r.stdout);
    }
}

/// They would turn the line around, or hide what is in it.
#[tokio::test]
async fn show_prints_no_invisible_characters_in_a_line() {
    let x = |s: &str| format!("\u{202e}{s}\u{200b}\u{feff}");
    let by = json!({"dev": x(ID), "term": x(ME), "name": x("boss")});
    let snap = json!({"key": N, "name": x("w"), "cwd": x("/a"), "first": x("why"), "end": {"how": x("ended"), "at": 1, "state": x("done"), "by": by}});
    let lines = json!([
        {"t": "open", "at": 1, "by": by},
        {"t": "in", "at": 1, "src": "text", "text": x("said")},
        {"t": "in", "at": 1, "src": "text", "text": x("")},
        {"t": "prog", "at": 1, "prog": x("claude")},
        {"t": "stop", "at": 1, "state": "done", "kind": x("k"), "seq": 1, "prog": x("claude"), "text": "\u{1f468}\u{200d}\u{1f469}"},
        {"t": "end", "at": 1, "how": "ended", "by": by},
    ]);
    let f = fake(move |_, _| vec![record(snap.clone(), false, lines.clone(), None)]).await;
    let r = f.rapp(&["show", "w"]).await;
    let (screen, rest): (Vec<&str>, Vec<&str>) = r.stdout.lines().partition(|l| l.starts_with("    "));
    assert!(!rest.concat().contains(['\u{202e}', '\u{200b}', '\u{feff}']), "{:?}", r.stdout);
    for words in ["名字：w", "目录：/a", "起因：why", " in text said", " in text -", " stop done k claude", "(boss)"] {
        assert!(rest.iter().any(|l| l.ends_with(words)), "{words}: {:?}", r.stdout);
    }
    // A screen is as it was.
    assert_eq!(screen, ["    \u{1f468}\u{200d}\u{1f469}"]);
    // A program that takes a directory from `ls` gets the one there is.
    let f = fake(|_, _| vec![json!({"ok": true, "device": ID, "terms": [{"id": W, "name": "w", "cwd": "/a\u{200c}b"}]})]).await;
    assert!(f.rapp(&["ls"]).await.stdout.contains("/a\u{200c}b"));
}

#[tokio::test]
async fn show_fetches_every_page() {
    const PAGES: u64 = 3;
    let line = |n: u64| json!({"t": "stop", "at": 1, "state": "done", "seq": n, "text": "\u{1b}\"中\n".repeat(200_000)});
    let f = fake(move |_, cmd| {
        let n = cmd["from"].as_u64().unwrap_or(0);
        vec![record(json!({"key": N, "page": n}), n == 0, json!([line(n)]), Some(n + 1).filter(|n| *n < PAGES))]
    })
    .await;
    let r = f.rapp(&["show", "w", "--json"]).await;
    assert!(r.stdout.len() > 5 << 20, "{}", r.stdout.len());
    let want = json!({"ok": true, "device": ID, "term": N_ID, "live": true, "snap": {"key": N, "page": 0}, "lines": (0..PAGES).map(line).collect::<Vec<_>>()});
    assert!(r.code == 0 && object(&r) == want);
    // The rest of the one that was found, whatever is called so by then.
    let page = |n: u64| json!({"cmd": "term_show", "device": null, "term": N_ID, "from": n});
    assert_eq!(f.asked(), [json!({"cmd": "term_show", "device": null, "term": "w"}), page(1), page(2)]);
    // Half of it is not it.
    let f = fake(move |n, _| match n {
        0 => vec![record(json!({"key": N}), false, json!([line(0)]), Some(9))],
        _ => vec![json!({"ok": false, "error": "not found", "device": ID})],
    })
    .await;
    let r = f.rapp(&["show", "w"]).await;
    one_line(&r);
    assert_eq!((r.code, r.stdout.as_str()), (1, ""));
}

#[tokio::test]
async fn what_hist_and_show_cannot_do_is_told() {
    let ids: Vec<String> = (10..40).map(|n| format!("term:pty:17967345{n}T00")).collect();
    for (args, reply, code, words) in [
        (&["show", "w"][..], json!({"error": "not found"}), 1, "rapp term hist"),
        (&["show", "w"], json!({"error": "ambiguous", "ids": ids[..2]}), 1, "term:pty:1796734510T00、term:pty:1796734511T00"),
        (&["show", "w"], json!({"error": "ambiguous", "ids": ids}), 1, "等 30 个"),
        (&["show", "w"], json!({"error": "unreadable", "term": N_ID}), 3, "读不出来"),
        (&["hist", "mac-b"], far(json!({"error": "other device"})), 3, "Mac-B：终端历史只能在它自己的设备上看"),
        (&["show", "mac-b/w"], far(json!({"error": "other device"})), 3, "Mac-B：终端历史只能在它自己的设备上看"),
        (&["hist"], json!({"error": "unknown cmd"}), 3, "版本旧"),
    ] {
        let error = reply["error"].clone();
        let mut reply = reply;
        reply["ok"] = json!(false);
        if reply["device"].is_null() {
            reply["device"] = json!(ID);
        }
        let f = fake(move |_, _| vec![reply.clone()]).await;
        let r = f.rapp(args).await;
        one_line(&r);
        assert!(r.code == code && r.stdout.is_empty() && r.stderr.contains(words) && r.stderr.len() < 600, "{args:?}: {} {}", r.code, r.stderr);
        let r = f.rapp(&[args, &["--json"]].concat()).await;
        assert_eq!((r.code, object(&r)["error"].clone()), (code, error), "{args:?}");
    }
    let f = fake(|_, _| vec![]).await;
    for args in [&["hist", "a", "b"][..], &["hist", ""], &["hist", "--lines", "3"], &["show"], &["show", "a", "b"], &["show", "w", "--lines", "3"]] {
        let r = f.rapp(&[args, &["--json"]].concat()).await;
        assert_eq!((r.code, object(&r)["error"].clone()), (2, json!("usage")), "{args:?}");
    }
    assert_eq!(f.asked(), Vec::<Value>::new());
}

#[tokio::test]
async fn forget_deletes_only_what_is_named() {
    let f = fake(|_, cmd| match cmd["cmd"] == "term_forget" {
        true => vec![json!({"ok": true, "forgot": 2})],
        false => vec![json!({"ok": true, "deleted": 1, "left": []})],
    })
    .await;
    let r = f.rapp(&["restore", "--forget"]).await;
    assert_eq!((r.code, r.stdout.as_str()), (0, "已清掉 2 个\n"));
    let r = f.rapp(&["restore", "--forget", "1796734500t00", N_ID, "00000000000000bb"]).await;
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "已删掉 1 份\n", ""));
    let asked = [json!({"cmd": "term_forget"}), json!({"cmd": "term_delete", "keys": ["1796734500t00", N_ID, "00000000000000bb"]})];
    assert_eq!(f.asked(), asked);
    // A name, a number of the list, a variable that is not set, another device's.
    for word in ["w", "2", "", "mini/1796734500T00", "../x"] {
        let r = f.rapp(&["restore", "--forget", N, word]).await;
        assert!(r.code == 2 && r.stdout.is_empty() && r.stderr.contains("编号"), "{word}: {} {}", r.code, r.stderr);
    }
    assert_eq!(f.asked(), asked);
}

#[tokio::test]
async fn what_was_not_deleted_is_told() {
    let left = |why: &str| json!({"ok": true, "deleted": 1, "left": [{"key": N, "why": why}]});
    for (why, words) in
        [("alive", "还开着"), ("restoring", "正在恢复"), ("may come", "5 分钟"), ("not found", "没有这份记录"), ("failed", "没有删掉"), ("later", "没有删掉")]
    {
        let reply = left(why);
        let r = fake(move |_, _| vec![reply.clone()]).await.rapp(&["restore", "--forget", N]).await;
        one_line(&r);
        assert_eq!((r.code, r.stdout.as_str()), (1, "已删掉 1 份\n"), "{why}");
        assert!(r.stderr.contains(N) && r.stderr.contains(words), "{why}: {}", r.stderr);
    }
    // Nothing deleted, and nobody says why.
    let r = fake(|_, _| vec![json!({"ok": true, "deleted": 0, "left": []})]).await.rapp(&["restore", "--forget", N]).await;
    one_line(&r);
    assert!(r.code == 1 && r.stdout.is_empty() && r.stderr.contains("没有成功"), "{} {}", r.code, r.stderr);
    for (error, words) in [("text terminal busy", "有终端没有回应"), ("the records could not be changed", "rapp term hist"), ("unknown cmd", "版本旧"), ("x\u{1b}y", "没有成功：xy")] {
        for args in [&["restore", "--forget"][..], &["restore", "--forget", N]] {
            let r = fake(move |_, _| vec![json!({"ok": false, "error": error})]).await.rapp(args).await;
            one_line(&r);
            assert!(r.code == 1 && r.stdout.is_empty() && r.stderr.contains(words), "{args:?}: {} {}", r.code, r.stderr);
        }
    }
}

/// A resume that took up the last conversation there says so on stderr, and is a success all the same.
#[tokio::test]
async fn a_resume_of_the_latest_says_it_may_be_another() {
    let reply = json!({"ok": true, "device": ID, "term": W, "convo": "latest"});
    let again = reply.clone();
    let f = fake(move |_, _| vec![reply.clone()]).await;
    let r = f.rapp(&["resume", "w"]).await;
    let warn = "接的是这个目录最近一次对话，可能不是原来那次\n";
    assert_eq!((r.code, r.stdout, r.stderr.as_str()), (0, format!("{ID}/{W}\nconvo=latest\n"), warn));
    let r = f.rapp(&["resume", "--json", "w"]).await;
    assert_eq!((r.code, object(&r), r.stderr.as_str()), (0, again, ""));
}
