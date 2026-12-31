//! Test double for `rapp-term serve`, with fake data: the same command line
//! (`serve --bind B --port P --token-env VAR --config term.json [--json]`), the same connections (a request
//! line, then the token line) and the same events (`listening`, `ended`, `exit`) as the real worker.
//! `term.json` is read afresh for each request and polled by `watch`: `allow:false` answers "terminal sessions
//! are off". The data: one session `term:pty:work`, and one `term:pty:<key>` for each key in `term.json`'s
//! `fake_rows`; one host with the launcher `Terminal` and the shell `zsh`. `open` answers `term:pty:opened`,
//! `rename` `{"ok":true}`. `view` says hello and echoes every line back. `park`, `resume`, `ended` and `record` answer
//! one fixed line each, a resumed or recorded terminal being `term:pty:<term>`; `park` of `term:pty:busy` is refused `busy`
//! with the state `working`, of `term:pty:stuck` `busy` with none. `term.log` next to argv[0] gets
//! `argv <arguments>` per start, `view <term> <lines>` per view (never the lines), `open <request>`,
//! `rename <request>`, `end <request>` (also `park`, `resume`, `ended`, `record`), `watch open` and `watch closed`. A `fake_rows` item is a key, or
//! `{"key","ps"?,"title"?,"fg"?,"name"?}`: the row then carries those fields. While `miss-lists` next to argv[0] holds
//! a number above 0, `list` takes one off it and answers with no session, as the real worker does for busy ones.
//! While `cut-watches` next to argv[0] holds a number above 0, a watch takes one off it after its first list and
//! closes, as a link that broke (the phone slept, the network changed) ends it.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::Duration;

const OFF: &str = "terminal sessions are off";
const INVALID: &str = "term.json is invalid";
static OUT: Mutex<()> = Mutex::new(());
/// Every open connection (by number), so stdin EOF can close them all.
static CONNS: Mutex<Vec<(u64, TcpStream)>> = Mutex::new(Vec::new());

fn emit(v: &Value) {
    let _g = OUT.lock().unwrap();
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn exit(code: i32, reason: &str) -> ! {
    emit(&json!({"event":"exit","code":code,"reason":reason}));
    std::process::exit(code)
}

fn bin_dir() -> std::path::PathBuf {
    let argv0 = std::path::PathBuf::from(std::env::args().next().unwrap_or_default());
    argv0.parent().unwrap_or(std::path::Path::new(".")).to_path_buf()
}

/// Appends to `term.log` next to argv[0] (tests give each case its own bin dir).
fn log(line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(bin_dir().join("term.log")) {
        let _ = writeln!(f, "{line}");
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    log(&format!("argv {}", args.join(" ")));
    if args.first().map(String::as_str) != Some("serve") {
        eprintln!("fake-rapp-term: usage: serve");
        std::process::exit(2)
    }
    let token = flag(&args, "--token-env").and_then(|v| std::env::var(v).ok()).filter(|t| !t.is_empty());
    let Some(token) = token else { exit(2, "the --token-env variable is not set") };
    let Some(config) = flag(&args, "--config") else { exit(2, "serve needs --config") };
    let bind = flag(&args, "--bind").unwrap_or_else(|| "127.0.0.1".into());
    let port: u16 = flag(&args, "--port").and_then(|p| p.parse().ok()).unwrap_or(0);
    let listener = TcpListener::bind((bind.as_str(), port)).unwrap_or_else(|_| exit(1, "could not listen"));
    emit(&json!({"event":"listening","port":listener.local_addr().unwrap().port()}));
    std::thread::spawn(move || {
        for (n, s) in (0u64..).zip(listener.incoming().flatten()) {
            CONNS.lock().unwrap().push((n, s.try_clone().unwrap()));
            let (token, config) = (token.clone(), config.clone());
            std::thread::spawn(move || {
                conn(s, &token, &config);
                // Its last handle goes, so the socket closes now: the shutdown in `view` alone, after the other
                // end's, left the service without EOF (macOS), unlike the real worker, which drops it.
                CONNS.lock().unwrap().retain(|(i, _)| *i != n);
            });
        }
    });
    let mut sink = Vec::new();
    let _ = std::io::stdin().lock().read_to_end(&mut sink);
    for (_, s) in CONNS.lock().unwrap().iter() {
        let _ = s.shutdown(Shutdown::Both);
    }
    // Let the views and watches that just lost their connection log and report `ended`, as the real worker does.
    std::thread::sleep(Duration::from_millis(200));
    exit(0, "stdin closed")
}

/// `term.json` as the text it has now and, when it can be used, its value.
fn config(path: &str) -> (String, Result<Value, &'static str>) {
    // No file is the default, as in the real worker.
    let text = match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".to_string(),
        r => r.unwrap_or_default(),
    };
    let v = serde_json::from_str::<Value>(&text).ok().filter(Value::is_object).ok_or(INVALID);
    let v = v.and_then(|v| if v["allow"] == json!(false) { Err(OFF) } else { Ok(v) });
    (text, v)
}

fn row(key: &str) -> Value {
    json!({"id":format!("term:pty:{key}"),"host":null,"name":key,"command":"bash","panes":1,"attached":0,"activity":0,"dead":false,"unread":false})
}

/// A `fake_rows` item: a key, or `{"key","ps"?,"title"?,"fg"?,"name"?,"host_agent"?}` whose other fields go on the row as they are.
fn fake_row(item: &Value) -> Option<Value> {
    if let Some(key) = item.as_str() {
        return Some(row(key));
    }
    let mut r = row(item["key"].as_str()?);
    for f in ["ps", "title", "fg", "name", "host_agent"] {
        if let Some(v) = item.get(f).filter(|v| !v.is_null()) {
            r[f] = v.clone();
        }
    }
    Some(r)
}

fn term_list(cfg: &Value) -> Value {
    let mut terms = vec![row("work")];
    terms.extend(cfg["fake_rows"].as_array().into_iter().flatten().filter_map(fake_row));
    let host = json!({"host":null,"launchers":["Terminal"],"shells":[{"name":"zsh","path":"/bin/zsh","default":true}]});
    json!({"terms":terms,"hosts":[host]})
}

/// Takes one off `miss-lists`; false when there is none left.
fn missed() -> bool {
    take_one("miss-lists")
}

/// Takes one off `cut-watches`; false when there is none left.
fn cut() -> bool {
    take_one("cut-watches")
}

/// Takes one off the count in `name` next to argv[0]; false when there is none left.
fn take_one(name: &str) -> bool {
    let path = bin_dir().join(name);
    let left = std::fs::read_to_string(&path).ok().and_then(|t| t.trim().parse::<u32>().ok()).unwrap_or(0);
    left > 0 && std::fs::write(&path, (left - 1).to_string()).is_ok()
}

fn send(s: &mut TcpStream, v: &Value) -> bool {
    writeln!(s, "{v}").is_ok()
}

fn conn(mut s: TcpStream, token: &str, config_path: &str) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    #[cfg(windows)]
    let _ = r.get_ref().set_read_timeout(Some(Duration::from_secs(30)));
    let (mut req, mut tok) = (String::new(), String::new());
    if !matches!(r.read_line(&mut req), Ok(1..)) || !matches!(r.read_line(&mut tok), Ok(1..)) {
        return;
    }
    let _ = s.set_read_timeout(None);
    #[cfg(windows)]
    let _ = r.get_ref().set_read_timeout(None);
    if tok.trim_end_matches('\n') != token {
        send(&mut s, &json!({"error":"bad token"}));
        return;
    }
    let Ok(req) = serde_json::from_str::<Value>(&req) else {
        send(&mut s, &json!({"error":"bad request"}));
        return;
    };
    let cfg = config(config_path).1;
    match req["op"].as_str() {
        Some("list") => {
            let list = |c| {
                let mut v = term_list(&c);
                if missed() {
                    v["terms"] = json!([]);
                }
                v
            };
            send(&mut s, &cfg.map_or_else(|e| json!({"error":e}), list));
        }
        Some("watch") => match cfg {
            Ok(_) => watch(s, r, config_path),
            Err(e) => {
                send(&mut s, &json!({"error":e}));
            }
        },
        Some("open") => {
            let v = match cfg {
                Err(e) => json!({"error":e}),
                Ok(_) => {
                    log(&format!("open {req}"));
                    json!({"id":"term:pty:opened"})
                }
            };
            send(&mut s, &v);
        }
        Some("rename") => {
            let v = match cfg {
                Err(e) => json!({"error":e}),
                Ok(_) => {
                    log(&format!("rename {req}"));
                    json!({"ok":true})
                }
            };
            send(&mut s, &v);
        }
        Some("end") => {
            let v = match cfg {
                Err(e) => json!({"error":e}),
                Ok(_) => {
                    log(&format!("end {req}"));
                    json!({"ok":true})
                }
            };
            send(&mut s, &v);
        }
        Some(verb @ ("park" | "resume" | "ended" | "record")) => {
            let v = match cfg {
                Err(e) => json!({"error":e}),
                Ok(_) => {
                    log(&format!("{verb} {req}"));
                    inventory(verb, req["term"].as_str().unwrap_or_default())
                }
            };
            send(&mut s, &v);
        }
        Some(verb @ ("restore" | "forget")) => {
            let v = match cfg {
                Err(e) => json!({"error":e}),
                Ok(c) => {
                    log(&format!("{verb} {req}"));
                    if verb == "restore" && c["fake_restore_error"].is_string() {
                        json!({"error":c["fake_restore_error"],"ids":["term:pty:r1"]})
                    } else if verb == "restore" {
                        json!({"ok":true,"ids":["term:pty:r1","term:pty:r2"]})
                    } else {
                        json!({"ok":true,"forgot":req["keys"].as_array().map_or(0, Vec::len)})
                    }
                }
            };
            send(&mut s, &v);
        }
        Some(verb @ ("front" | "reset")) => {
            let v = match cfg {
                Err(e) => json!({"error":e}),
                Ok(_) => {
                    log(&format!("{verb} {req}"));
                    if req["term"] == "term:pty:gone" { json!({"error":"not-found"}) } else { json!({"ok":true}) }
                }
            };
            send(&mut s, &v);
        }
        // `rapp term ls` (serve's `told`): the rows as `list` has them, each with its id, name and `host_agent`.
        Some("told") => {
            let v = match cfg {
                Err(e) => json!({"error":e}),
                Ok(c) => {
                    let rows = term_list(&c)["terms"].as_array().cloned().unwrap_or_default();
                    let told = |r: &Value| {
                        let mut t = json!({"id": r["id"], "name": r["name"]});
                        if r["host_agent"] == true {
                            t["host_agent"] = json!(true);
                        }
                        t
                    };
                    json!({"ok":true,"busy":false,"terms":rows.iter().map(told).collect::<Vec<_>>()})
                }
            };
            send(&mut s, &v);
        }
        Some("saved") => {
            log("saved");
            send(&mut s, &json!({"ok":true,"saved":[{"key":"k1","name":"train","saved":1,"boot":1,"cwd":"/tmp/p"}]}));
        }
        Some("view") => view(s, r, &req, cfg.err()),
        _ => {
            send(&mut s, &json!({"error":"bad request"}));
        }
    }
}

/// The answer to `park`, `resume`, `ended` or `record` (`verb`) of `term`.
fn inventory(verb: &str, term: &str) -> Value {
    let id = format!("term:pty:{term}");
    match verb {
        // As a run whose program works, and as one whose holder did not answer.
        "park" if term == "term:pty:busy" => json!({"error":"busy","state":"working","term":term}),
        "park" if term == "term:pty:stuck" => json!({"error":"busy","term":term}),
        "park" => json!({"ok":true}),
        "resume" => json!({"ok":true,"term":id,"convo":"latest"}),
        "ended" => json!({"ok":true,"rows":[{"key":"1796734500T00","name":"n","how":"parked","at":1}],"next":1}),
        _ => json!({"ok":true,"term":id,"live":false,"row":{"key":term,"name":"n"},"lines":[{"t":"open","at":1}]}),
    }
}

/// The list now, and again within 100 ms of `term.json` changing, until the other end closes.
fn watch(mut s: TcpStream, mut r: BufReader<TcpStream>, config_path: &str) {
    log("watch open");
    let _ = s.set_read_timeout(Some(Duration::from_millis(20)));
    #[cfg(windows)]
    let _ = r.get_ref().set_read_timeout(Some(Duration::from_millis(20)));
    let (mut last, mut sent): (Option<String>, Option<Value>) = (None, None);
    'run: loop {
        let (text, cfg) = config(config_path);
        if last.as_ref() != Some(&text) {
            last = Some(text);
            match cfg {
                Err(OFF) => {
                    send(&mut s, &json!({"error":OFF}));
                    break;
                }
                // Halfway through being rewritten, perhaps: the list stays as it was.
                Err(_) => {}
                Ok(c) => {
                    let list = term_list(&c);
                    if sent.as_ref() != Some(&list) {
                        if !send(&mut s, &list) {
                            break;
                        }
                        sent = Some(list);
                        if cut() {
                            break 'run;
                        }
                    }
                }
            }
        }
        // Anything the other end writes is ignored; its close ends the watch.
        let mut buf = [0u8; 256];
        loop {
            match r.read(&mut buf) {
                Ok(0) => break 'run,
                Ok(_) => {}
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => break,
                Err(_) => break 'run,
            }
        }
    }
    let _ = s.shutdown(Shutdown::Both);
    log("watch closed");
}

/// Hello, then every line received is sent back as it came; the count of lines after the token line is the
/// view's inputs.
fn view(mut s: TcpStream, mut r: BufReader<TcpStream>, req: &Value, off: Option<&str>) {
    if let Some(e) = off {
        send(&mut s, &json!({"t":"error","error":e}));
        return;
    }
    let term = req["term"].as_str().unwrap_or_default().to_string();
    send(&mut s, &json!({"t":"hello","fake":true,"term":term}));
    let (mut n, mut line) = (0u64, Vec::new());
    loop {
        line.clear();
        match r.read_until(b'\n', &mut line) {
            Ok(1..) if line.ends_with(b"\n") => {
                n += 1;
                if s.write_all(&line).is_err() {
                    break;
                }
            }
            _ => break,
        }
    }
    log(&format!("view {term} {n}"));
    if let Some(sid) = req["sid"].as_u64() {
        emit(&json!({"event":"ended","sid":sid,"term":term,"inputs":n}));
    }
    let _ = s.shutdown(Shutdown::Both);
}
