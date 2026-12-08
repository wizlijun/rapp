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
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::watch;

/// Another device that is sent a file of `size` bytes, for as long as `asker` is there.
struct Other<'a> {
    state: &'a State,
    device: &'a str,
    asker: Asker,
    size: u64,
    far: watch::Sender<(u64, u64)>,
}

impl Taker for Other<'_> {
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        ask(self.state, self.device, op, &self.asker).await
    }

    /// No update restarts the service while bytes move.
    fn moves(&self, sent: u64) {
        self.state.activity.touch();
        self.far.send_replace((sent, self.size));
    }

    async fn unwanted(&self) {
        self.asker.gone().await
    }
}

/// Sends `file` (absolute) into session `term` of `device`: `{"ok":true,"path","addr"}` with its path there, and one line in
/// the trace. `ui`: a person did. `again` as in `send::put`. `far` has how much of it is there, and its size
/// (`send::telling`). When `asker` goes away the transfer is broken off.
pub async fn put(state: &Arc<State>, (device, term): (&str, &str), file: &str, (ui, again): (bool, bool), far: watch::Sender<(u64, u64)>, asker: Asker) -> Value {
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
            let sent = send::put(&Other { state, device, asker, size: src.size, far }, device, term, src, again, &mut moved).await;
            (path.to_string_lossy().into_owned(), sent.unwrap_or_else(|e| err(&e)))
        }
    };
    let line = rapp_conn::res::log::sent(ts, device, (term, &path), ui, moved, &r);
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
        let (far, at) = watch::channel((0, 0));
        attended(&mut tokio::io::BufReader::new(conn), |asker| async move { Other { state, device: "123456789", asker, size: 5, far }.moves(1) }).await;
        assert!(!state.activity.quiet_for(long));
        assert_eq!(*at.borrow(), (1, 5));
    }
}
