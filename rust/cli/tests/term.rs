//! `rapp term ls|open|send|read|wait|end` against a fake service IPC: what is asked, what is printed, the exit codes.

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
    for (args, reply, want, out) in [
        (&["ls"][..], &all, json!({"cmd": "term_ls", "device": null}), format!("{W}\tw\t-\t-\t-\t-\t-\n")),
        (&["ls", "mini"], &all, json!({"cmd": "term_ls", "device": "mini"}), format!("{W}\tw\t-\t-\t-\t-\t-\n")),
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
    for args in [&["ls"][..], &["open"], &["send", "w", SECRET], &["read", "w"], &["wait", "w"], &["end", "w"]] {
        let r = rapp(dir.path(), &[args, &["--json"]].concat()).await;
        one_line(&r);
        assert_eq!((r.code, object(&r)["error"].clone()), (3, json!("not_running")), "{args:?}");
    }
}

#[tokio::test]
async fn a_service_that_goes_without_an_answer_leaves_it_open() {
    let f = fake(|_, _| vec![]).await;
    for (args, code) in [(&["ls"][..], "busy"), (&["open"], "unsure"), (&["send", "w", SECRET], "unsure"), (&["end", "w"], "unsure")] {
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
