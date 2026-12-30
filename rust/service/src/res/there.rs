//! Opening a handed-over file on the device it is on, in its default app, for a person at another one, who then looks at
//! that app (spec §6.3, §16): what is asked of this device (`open_there`), and asking another (`ask`).

use super::fetch::{addressed, unasked};
use super::local::{here, in_time, now_ms, open, own_lack};
use super::serve::ANSWER_WAIT;
use crate::state::State;
use crate::workers;
use rapp_conn::res::fetch::opened_anew;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

/// What opening could run, by extension: `_runs` in `gui/lib/view/show_copy.dart`, which must follow a change here, and
/// the other way round.
const RUNS: &[&str] = &[
    "command", "tool", "sh", "bash", "zsh", "fish", "csh", "ksh", "app", "pkg", "mpkg", "dmg", "jar", "apk", "exe",
    "msi", "bat", "cmd", "com", "scr", "ps1", "vbs", "vbe", "wsf", "wsh", "hta", "lnk", "url", "reg", "cpl", "pif",
    "desktop", "appimage", "run", "deb", "rpm", "scpt", "scptd", "applescript", "workflow", "terminal", "webloc",
    "inetloc", "fileloc", "action", "prefpane", "mobileconfig", "pl", "iso", "sparseimage", "sparsebundle", "afploc",
    "ftploc", "vncloc", "jnlp", "webarchive", "application", "appref-ms", "msix", "msixbundle", "appx", "appxbundle",
    "appinstaller", "msp", "sct", "wsc", "scf", "settingcontent-ms", "library-ms", "search-ms", "diagcab", "rdp",
    "xll", "pyc", "osascript", "ipa", "xpi", "crx", "vsix", "img", "cdr", "vhd", "vhdx",
];

/// Windows runs these on a double click: `_runsOnWindows` in `gui/lib/view/show_copy.dart`, which must follow a change
/// here, and the other way round.
const RUNS_ON_WINDOWS: &[&str] = &["js", "jse", "py", "pyw", "pyz", "rb", "php", "lua", "msc", "chm"];

/// Whether opening the file at `path` could run something. Blocks.
pub(crate) fn runnable(path: &Path) -> bool {
    #[cfg(unix)]
    if std::fs::metadata(path).is_ok_and(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0) {
        return true;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.trim_end_matches(['.', ' '])
        .rsplit_once('.')
        .is_some_and(|(_, ext)| RUNS.contains(&ext) || (cfg!(windows) && RUNS_ON_WINDOWS.contains(&ext)))
}

/// Opens `path`, which session `term` has handed over, on this device: `{"ok":true,"app","name"}` with the app it is in, or
/// the refusal. It counts as a person's tap. One line in the trace, with `from` (its `dir` and `peer`).
pub async fn open_there(state: &Arc<State>, term: &str, path: &str, from: (&'static str, Option<String>)) -> Value {
    let (ts, mut path) = (now_ms(), path.to_string());
    let r = opened(state, term, &mut path, from.clone()).await.map_or_else(|r| r, ok);
    if let Ok((data, device)) = here(state) {
        let how = state.res.list(term).iter().find(|g| g.path.to_str() == Some(&path)).map(|g| g.how.as_str());
        let result = r["error"].as_str().unwrap_or("ok");
        let line = json!({"ts": ts, "op": "open", "dir": from.0, "peer": from.1, "term": term, "path": path, "bytes": 0, "how": how, "ui": true, "result": result});
        super::log::noted(state, data, device, line).await;
    }
    r
}

/// The app `path` is open in; `path` is then the one that was opened.
async fn opened(state: &Arc<State>, term: &str, path: &mut String, from: (&'static str, Option<String>)) -> Result<Value, Value> {
    crate::term::allowed(state).map_err(|e| err(&e))?;
    if !workers::opens_files(state) {
        return Err(err("not supported"));
    }
    // Only for its check: the app opens the file itself, by its path. What has taken its place since is opened instead.
    let file = in_time(ANSWER_WAIT, open(state, term, path, true, from)).await?.path;
    *path = file.to_string_lossy().into_owned();
    if tokio::task::spawn_blocking(move || runnable(&file)).await.unwrap_or(true) {
        return Err(err("runnable"));
    }
    workers::open_file(state, path).await.map_err(err)
}

/// IPC `res_open` `{"addr"}`: the file of that address, opened on its device, and that one's reply, or what kept it from
/// being asked.
pub async fn ask(state: &Arc<State>, cmd: &Value) -> Value {
    let own = match here(state) {
        Ok((_, own)) => own,
        Err(r) => return own_lack(r),
    };
    let Some((device, term, path)) = addressed(cmd) else { return err("bad address") };
    if device == own {
        return open_there(state, &term, &path, ("local", None)).await;
    }
    match crate::pipe::request(state, &device, &Op::ResOpen { term, path }).await {
        Ok(r) => opened_anew(&r),
        Err(e) => err(&unasked(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn what_could_run_is_runnable() {
        let t = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let p = t.path().join(name);
            fs::write(&p, "x").unwrap();
            p
        };
        for ext in RUNS {
            assert!(runnable(&file(&format!("a.{ext}"))), "{ext}");
        }
        for name in ["a.b.COMMAND", ".command", "a.sh. ."] {
            assert!(runnable(&file(name)), "{name}");
        }
        for name in ["a.md", "a.pdf", "a.png", "command", "a.command.md"] {
            assert!(!runnable(&file(name)), "{name}");
        }
        #[cfg(windows)]
        for ext in RUNS_ON_WINDOWS {
            assert!(runnable(&file(&format!("a.{ext}"))), "{ext}");
        }
        #[cfg(unix)]
        for mode in [0o744, 0o654, 0o645] {
            let p = file(&format!("{mode:o}.md"));
            fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
            assert!(runnable(&p), "{mode:o}");
        }
    }

    #[test]
    fn the_list_is_the_app_s() {
        let dart = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../gui/lib/view/show_copy.dart")).unwrap();
        let list = dart.split_once("const _runs = {").unwrap().1.split_once('}').unwrap().0;
        assert_eq!(list.split('\'').skip(1).step_by(2).collect::<Vec<_>>(), RUNS);
        let win = dart.split_once("const _runsOnWindows = {").unwrap().1.split_once('}').unwrap().0;
        assert_eq!(win.split('\'').skip(1).step_by(2).collect::<Vec<_>>(), RUNS_ON_WINDOWS);
    }

    #[cfg(target_os = "macos")]
    mod on_a_mac {
        use super::*;
        use crate::res::grants::{Grant, How};
        use crate::term_cmd::tests::{dev, Dev, ID};
        use std::os::unix::fs::PermissionsExt;
        use std::path::PathBuf;

        const T: &str = "term:pty:00000000000000aa";

        /// A service with the session `T`, whose `rapp-host` only says `says` and keeps what it was asked.
        async fn service(says: &str) -> Dev {
            let d = dev(|req| (req["op"] == "list").then(|| json!({"terms": [{"id": T}]}))).await;
            let host = d.dir.path().join("rapp-host");
            fs::write(d.dir.path().join("says"), says).unwrap();
            fs::write(&host, "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"${0%/*}/asked\"\ncat \"${0%/*}/says\"\n").unwrap();
            fs::set_permissions(&host, PermissionsExt::from_mode(0o755)).unwrap();
            d
        }

        fn asked(d: &Dev) -> String {
            fs::read_to_string(d.dir.path().join("asked")).unwrap_or_default()
        }

        fn add(d: &Dev, path: PathBuf, how: How) -> String {
            d.svc.state.res.add(T, Grant { path: path.clone(), how, by: T.into(), at: 1, seen: None, ok: false, dir: false, opened: false });
            path.to_str().unwrap().into()
        }

        /// The file `name`, on the list of `T`.
        fn listed(d: &Dev, name: &str, how: How) -> String {
            let path = fs::canonicalize(d.dir.path()).unwrap().join(name);
            fs::write(&path, "x").unwrap();
            add(d, path, how)
        }

        async fn open(d: &Dev, path: &str) -> Value {
            open_there(&d.svc.state, T, path, ("out", Some("987654321".into()))).await
        }

        /// The trace, each line as `[op, path, how, result]`.
        fn trace(d: &Dev) -> Vec<Value> {
            let days = fs::read_dir(d.dir.path().join("devices").join(ID).join("res-log")).unwrap();
            let text: String = days.map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect();
            let line = |l: &str| {
                let l: Value = serde_json::from_str(l).unwrap();
                assert_eq!((&l["dir"], &l["peer"], &l["term"], &l["bytes"], &l["ui"]), (&json!("out"), &json!("987654321"), &json!(T), &json!(0), &json!(true)));
                json!([l["op"], l["path"], l["how"], l["result"]])
            };
            text.lines().map(line).collect()
        }

        #[tokio::test]
        async fn a_handed_over_file_is_opened() {
            let d = service(r#"{"app":"com.apple.Preview","name":"预览"}"#).await;
            let (said, seen) = (listed(&d, "报告 1.pdf", How::Said), listed(&d, "seen.md", How::Screen));
            for path in [&said, &seen] {
                assert_eq!(open(&d, path).await, ok(json!({"app": "com.apple.Preview", "name": "预览"})));
            }
            assert_eq!(asked(&d), format!("open-file\n{said}\n--json\nopen-file\n{seen}\n--json\n"));
            assert!(d.svc.state.res.list(T).iter().any(|g| g.path.ends_with("seen.md") && g.ok), "it counts as a tap");
            let want = [json!(["open", said, "said", "ok"]), json!(["ok", seen, "screen", "ok"]), json!(["open", seen, "screen", "ok"])];
            assert_eq!(trace(&d), want);
        }

        #[tokio::test]
        async fn what_may_not_be_read_or_could_run_never_gets_to_the_worker() {
            let d = service(r#"{"app":"a","name":"n"}"#).await;
            let other = fs::canonicalize(d.dir.path()).unwrap().join("other.md");
            fs::write(&other, "x").unwrap();
            let other = other.to_str().unwrap().to_string();
            // No such file: nothing of the real one is touched.
            let secret = add(&d, crate::res::local::user_home().unwrap().join(".ssh/rapp-test-none"), How::Said);
            let run = listed(&d, "a.command", How::Said);
            for (path, why) in [(&other, "not handed over"), (&secret, "denied"), (&run, "runnable")] {
                assert_eq!(open(&d, path).await, err(why), "{path}");
            }
            fs::write(d.dir.path().join("local/term.json"), r#"{"allow":false}"#).unwrap();
            assert_eq!(open(&d, &run).await, err("terminal sessions are off"));
            assert_eq!(asked(&d), "");
            let results: Vec<Value> = trace(&d).iter().map(|l| l[3].clone()).collect();
            assert_eq!(results, ["not handed over", "denied", "runnable", "terminal sessions are off"]);
        }

        #[tokio::test]
        async fn what_the_worker_refuses_is_passed_on() {
            let d = service("").await;
            let path = listed(&d, "a.md", How::Said);
            // Anything but its two words could have the path in it.
            for (says, why) in [(r#"{"error":"no app"}"#, "no app"), (r#"{"error":"runnable"}"#, "runnable"), (r#"{"error":"/x/a.md"}"#, "failed"), (r#"{"app":"a"}"#, "failed"), ("", "failed")] {
                fs::write(d.dir.path().join("says"), says).unwrap();
                assert_eq!(open(&d, &path).await, err(why), "{says}");
            }
        }
    }
}
