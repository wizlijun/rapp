//! Sending a file into a session of another device (spec §4.2, put).

use super::fetch::{ask, refusal};
use super::local::{fit, here, now_ms, open_file, Open};
use super::serve::send;
use super::{store, BROKEN, IDLE};
use crate::activity::Activity;
use crate::ipc::Asker;
use crate::state::State;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, read_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

/// How long the other device has for its last word after the last byte: what is still on its way (1 MiB in a channel)
/// can take minutes through a slow relay.
const LAST_WAIT: Duration = Duration::from_secs(300);
/// The same when it takes no more bytes: why not may come right behind.
const WHY_WAIT: Duration = Duration::from_secs(5);
/// Every byte was sent but the connection went, or the other device kept silent, before its last word.
const NO_ANSWER: &str = "no answer";

/// Sends `file` (absolute) into session `term` of `device`: `{"ok":true,"path","addr"}` with its path there, and one line in
/// the trace. When `asker` goes away the transfer is broken off.
pub async fn put(state: &Arc<State>, device: &str, term: &str, file: &str, asker: Asker) -> Value {
    // This device's own lack, not the other one's: the program words these as "here".
    let (data, own) = match here(state) {
        Ok(h) => h,
        Err(r) => return err(if r["error"] == "not supported" { "no data here" } else { "no id here" }),
    };
    let (ts, mut moved) = (now_ms(), 0);
    let (asked, root) = (PathBuf::from(file), data.clone());
    let opened = tokio::task::spawn_blocking(move || source(&asked, &root)).await.unwrap_or(Err("failed"));
    let (path, r) = match opened {
        Err(e) => (file.to_string(), err(e)),
        Ok(f) => {
            let path = f.path.to_string_lossy().into_owned();
            // As it is called here, also when that is a link.
            let name = Path::new(file).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            (path, hand(state, (device, term), name, f, &asker, &mut moved).await.unwrap_or_else(|e| err(&e)))
        }
    };
    let result = r["error"].as_str().unwrap_or("ok");
    let line = json!({"ts": ts, "op": "put", "dir": "out", "peer": device, "term": term, "path": path, "bytes": moved, "how": null, "ui": false, "result": result});
    super::log::noted(state, data, own, line).await;
    r
}

/// The file at `path`, open; what may not be handed over may not be sent either.
fn source(path: &Path, data: &Path) -> Result<Open, &'static str> {
    let (path, _) = fit(path, &rapp_net::config::user_home(), data)?;
    let (file, m) = open_file(&path).map_err(|e| if e == "gone" { "no file" } else { e })?;
    Ok(Open { file, path, size: m.len(), mtime: store::mtime_ms(&m) })
}

/// `res_put` to the other device, and the reply for the program. Nothing that one says is taken at its word.
async fn hand(state: &State, (device, term): (&str, &str), name: String, f: Open, asker: &Asker, moved: &mut u64) -> Result<Value, String> {
    let op = Op::ResPut { term: term.into(), name, size: f.size, offset: 0, mtime: f.mtime };
    let (s, head) = ask(state, device, &op, asker).await?;
    let have = head["have"].as_u64().filter(|h| *h <= f.size).ok_or("bad reply")?;
    let last = upload(s, f.file, (have, f.size), (&state.activity, asker), moved).await?;
    if last["ok"] != true {
        return Err(refusal(&last));
    }
    let path = last["path"].as_str().filter(|p| absolute(p)).ok_or("bad reply")?;
    Ok(ok(json!({"path": path, "addr": rapp_net::res_addr::format(device, term, path)})))
}

/// Whether `path` is absolute on the system it comes from, whichever that is.
fn absolute(path: &str) -> bool {
    path.starts_with('/') || path.starts_with(r"\\") || matches!(path.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic())
}

/// Sends the bytes of `file` from `have` to `size` (`range`), and gives the other device's last line. That one may refuse
/// at any point and then read no more, so it is listened to all the while.
async fn upload(s: Pipe, file: std::fs::File, range: (u64, u64), (activity, asker): (&Activity, &Asker), moved: &mut u64) -> Result<Value, &'static str> {
    let (mut r, mut w) = tokio::io::split(s);
    let mut last = std::pin::pin!(read_json(&mut r));
    let sending = async {
        let end = send(&mut w, file, range, activity, moved).await;
        if end == "ok" {
            let _ = timeout(IDLE, w.flush()).await;
        }
        end
    };
    let end = tokio::select! {
        biased;
        end = sending => end,
        said = &mut last => return match said {
            Ok(v) if v["ok"] == true => Err("bad reply"),
            said => said.map_err(|_| BROKEN),
        },
        _ = asker.gone() => return Err(BROKEN),
    };
    let wait = match end {
        "ok" => LAST_WAIT,
        BROKEN => WHY_WAIT,
        _ => return Err(end),
    };
    tokio::select! {
        said = timeout(wait, last) => match said {
            Ok(Ok(v)) if end == "ok" || v["ok"] != true => Ok(v),
            // Every byte went, so the file may have landed: sending again would make a copy.
            _ if end == "ok" => Err(NO_ANSWER),
            _ => Err(BROKEN),
        },
        _ = asker.gone() => Err(BROKEN),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::attended;
    use rapp_net::line::write_json;
    use std::io::Write;
    use tokio::io::{AsyncReadExt, DuplexStream};

    /// What `upload` gives for a file of `len` bytes announced with 3000, and how many it sent, against `far`.
    async fn run<F: std::future::Future<Output = ()>>(len: usize, far: impl FnOnce(DuplexStream) -> F) -> (Result<Value, &'static str>, u64) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(&vec![7; len]).unwrap();
        let (near, other) = tokio::io::duplex(1000);
        let ((_program, conn), used, mut moved) = (tokio::io::duplex(1), Activity::default(), 0);
        let (mut conn, count, activity, file) = (tokio::io::BufReader::new(conn), &mut moved, &used, f.reopen().unwrap());
        let work = attended(&mut conn, |asker| async move { upload(Box::new(near), file, (0, 3000), (activity, &asker), count).await });
        let other = async {
            far(other).await;
            std::future::pending::<()>().await
        };
        let r = tokio::select! {
            r = work => r,
            _ = other => unreachable!(),
        };
        (r, moved)
    }

    /// Takes all 3000 bytes, and says so `secs` later.
    async fn late(mut s: DuplexStream, secs: u64) {
        s.read_exact(&mut [0; 3000]).await.unwrap();
        tokio::time::sleep(Duration::from_secs(secs)).await;
        let _ = write_json(&mut s, &ok(json!({}))).await;
        std::future::pending().await
    }

    #[tokio::test(start_paused = true)]
    async fn the_last_word_may_take_five_minutes() {
        assert_eq!(run(3000, |s| late(s, 299)).await, (Ok(ok(json!({}))), 3000));
        assert_eq!(run(3000, |s| late(s, 301)).await, (Err(NO_ANSWER), 3000));
    }

    #[tokio::test]
    async fn a_connection_lost_after_the_last_byte_is_no_answer() {
        let gone = |mut s: DuplexStream| async move {
            s.read_exact(&mut [0; 3000]).await.unwrap();
            drop(s);
            std::future::pending().await
        };
        assert_eq!(run(3000, gone).await, (Err(NO_ANSWER), 3000));
    }

    #[tokio::test(start_paused = true)]
    async fn one_that_takes_no_more_is_given_up() {
        let began = tokio::time::Instant::now();
        let still = |s: DuplexStream| async move {
            let _open = s;
            std::future::pending().await
        };
        assert_eq!(run(3000, still).await, (Err(BROKEN), 1000));
        assert_eq!(began.elapsed(), IDLE + WHY_WAIT);
    }

    #[tokio::test]
    async fn a_file_that_got_shorter_has_changed() {
        let all = |mut s: DuplexStream| async move {
            let _ = s.read_to_end(&mut Vec::new()).await;
        };
        assert_eq!(run(2000, all).await, (Err("changed"), 2000));
    }

    #[tokio::test]
    async fn done_before_the_last_byte_is_no_answer() {
        let early = |mut s: DuplexStream| async move {
            write_json(&mut s, &ok(json!({"path":"/a"}))).await.unwrap();
            std::future::pending().await
        };
        assert_eq!(run(3000, early).await.0, Err("bad reply"));
    }

    #[test]
    fn absolute_table() {
        for p in ["/a", r"C:\a", "C:/a", r"\\?\C:\a"] {
            assert!(absolute(p), "{p}");
        }
        for p in ["", "a", "a/b", "C:", "C:a", r"\a"] {
            assert!(!absolute(p), "{p}");
        }
    }
}
