//! Sending a file into a session of another device (spec §4.2, put), for a program of this one.

use super::fetch::ask;
use super::local::{fit, here, now_ms, open_file, own_lack, user_home};
use super::store;
use crate::ipc::Asker;
use crate::state::State;
use rapp_conn::res::send::{self, Source, Taker};
use rapp_conn::Pipe;
use rapp_net::line::err;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Another device, for as long as `asker` is there.
struct Other<'a> {
    state: &'a State,
    device: &'a str,
    asker: Asker,
}

impl Taker for Other<'_> {
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        ask(self.state, self.device, op, &self.asker).await
    }

    /// No update restarts the service while bytes move.
    fn moves(&self, _: u64) {
        self.state.activity.touch();
    }

    async fn unwanted(&self) {
        self.asker.gone().await
    }
}

/// Sends `file` (absolute) into session `term` of `device`: `{"ok":true,"path","addr"}` with its path there, and one line in
/// the trace. When `asker` goes away the transfer is broken off.
pub async fn put(state: &Arc<State>, device: &str, term: &str, file: &str, asker: Asker) -> Value {
    let (data, own) = match here(state) {
        Ok(h) => h,
        Err(r) => return own_lack(r),
    };
    let (ts, mut moved) = (now_ms(), 0);
    let (asked, root) = (PathBuf::from(file), data.clone());
    let opened = tokio::task::spawn_blocking(move || source(&asked, &root)).await.unwrap_or(Err("failed"));
    let (path, r) = match opened {
        Err(e) => (file.to_string(), own_lack(err(e))),
        Ok((path, src)) => {
            let sent = send::put(&Other { state, device, asker }, device, term, src, &mut moved).await;
            (path.to_string_lossy().into_owned(), sent.unwrap_or_else(|e| err(&e)))
        }
    };
    let result = r["error"].as_str().unwrap_or("ok");
    let line = json!({"ts": ts, "op": "put", "dir": "out", "peer": device, "term": term, "path": path, "bytes": moved, "how": null, "ui": false, "result": result});
    super::log::noted(state, data, own, line).await;
    r
}

/// The file at `path`, links followed, and open; what may not be handed over may not be sent either. It is called there as
/// it is here, also when that is a link.
fn source(path: &Path, data: &Path) -> Result<(PathBuf, Source), &'static str> {
    let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let (path, _) = fit(path, &user_home()?, data)?;
    let (file, m) = open_file(&path).map_err(|e| if e == "gone" { "no file" } else { e })?;
    Ok((path, Source { file, size: m.len(), mtime: store::mtime_ms(&m), name }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::attended;
    use crate::term_cmd::tests::dev;

    #[tokio::test]
    async fn an_update_waits_while_a_file_goes() {
        let d = dev(|_| None).await;
        let (state, long) = (&d.svc.state, std::time::Duration::from_secs(600));
        assert!(state.activity.quiet_for(long));
        let (_program, conn) = tokio::io::duplex(1);
        attended(&mut tokio::io::BufReader::new(conn), |asker| async move { Other { state, device: "123456789", asker }.moves(1) }).await;
        assert!(!state.activity.quiet_for(long));
    }
}
