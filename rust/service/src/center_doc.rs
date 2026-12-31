//! The service reading and writing a document of the center service's prefs (`/prefs/v1/<name>`), the way the CLI's
//! `center` does: read, change, write with the `at` it read as `base`; a 409 reads again and changes that once more.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::timeout;

use crate::outbox::send::{connect, Conn};
use crate::outbox::{Dial, StateDial};
use crate::state::State;

const WAIT: Duration = Duration::from_secs(10);
/// The most of a document read.
const DOC_MAX: usize = 4 << 20;

/// The way to the chosen center service, if there is one.
pub(crate) fn dest(state: &Arc<State>) -> Option<StateDial> {
    state.sinks.dest(crate::sink::own_id(state).as_deref()).map(|dest| StateDial { state: state.clone(), dest })
}

/// Whether a center service is chosen (nothing is dialed).
pub(crate) fn has_center(state: &Arc<State>) -> bool {
    dest(state).is_some()
}

/// A checked connection to the service `d` reaches.
pub(crate) async fn open<D: Dial>(d: &D) -> Result<Conn, &'static str> {
    let pipe = timeout(WAIT, d.dial()).await.map_err(|_| "timeout")?.map_err(|_| "dial")?;
    timeout(WAIT, connect(pipe)).await.map_err(|_| "timeout")?
}

/// A checked connection to the chosen center service, for several requests in a row; `no_center` without one.
pub(crate) async fn conn(state: &Arc<State>) -> Result<Conn, &'static str> {
    open(&dest(state).ok_or("no_center")?).await
}

/// Document `name` as (at, data); one that is not there is (0, null). `no_center` without a center service.
pub(crate) async fn get_doc(state: &Arc<State>, name: &str) -> Result<(u64, Value), &'static str> {
    let d = dest(state).ok_or("no_center")?;
    get_with(&mut open(&d).await?, name).await
}

/// `GET path` of the center service as JSON (at most `max` bytes); `no_center` without one.
pub(crate) async fn get_json(state: &Arc<State>, path: &str, max: usize) -> Result<Value, &'static str> {
    let d = dest(state).ok_or("no_center")?;
    let mut c = open(&d).await?;
    let (status, body) = timeout(WAIT, c.get(path, max)).await.map_err(|_| "timeout")??;
    if status != 200 {
        return Err("status");
    }
    serde_json::from_slice(&body).map_err(|_| "reply")
}

/// Reads document `name`, changes it with `change` and writes it back at `now_ms` (or just after the one read).
pub(crate) async fn edit_doc(state: &Arc<State>, name: &str, now_ms: u64, change: &(dyn Fn(Value) -> Value + Sync)) -> Result<(), &'static str> {
    let d = dest(state).ok_or("no_center")?;
    edit_with(&mut open(&d).await?, name, now_ms, change).await
}

pub(crate) async fn get_with(c: &mut Conn, name: &str) -> Result<(u64, Value), &'static str> {
    let (status, body) = timeout(WAIT, c.get(&format!("/prefs/v1/{name}"), DOC_MAX)).await.map_err(|_| "timeout")??;
    match status {
        200 => {
            let v: Value = serde_json::from_slice(&body).map_err(|_| "reply")?;
            Ok((v.get("at").and_then(Value::as_u64).ok_or("reply")?, v.get("data").cloned().unwrap_or(Value::Null)))
        }
        404 => Err("too_old"),
        _ => Err("status"),
    }
}

/// [`edit_with`] with a change that may refuse: then nothing is written and its error is given (inside). On a 409 it is
/// asked again with what is there then. Gives the data written.
pub(crate) async fn try_edit_with<E>(c: &mut Conn, name: &str, now_ms: u64, change: &(dyn Fn(Value) -> Result<Value, E> + Sync)) -> Result<Result<Value, E>, &'static str> {
    let path = format!("/prefs/v1/{name}");
    for _ in 0..2 {
        let (base, data) = get_with(c, name).await?;
        let data = match change(data) {
            Ok(d) => d,
            Err(e) => return Ok(Err(e)),
        };
        let body = json!({"at": now_ms.max(base.saturating_add(1)), "base": base, "data": data});
        match timeout(WAIT, c.put_json(&path, &body)).await.map_err(|_| "timeout")?? {
            200..=299 => return Ok(Ok(body["data"].clone())),
            409 => continue,
            404 => return Err("too_old"),
            413 => return Err("too_big"),
            _ => return Err("status"),
        }
    }
    Err("stale")
}

/// Two 409 in a row is `stale`.
pub(crate) async fn edit_with(c: &mut Conn, name: &str, now_ms: u64, change: &(dyn Fn(Value) -> Value + Sync)) -> Result<(), &'static str> {
    let path = format!("/prefs/v1/{name}");
    for _ in 0..2 {
        let (base, data) = get_with(c, name).await?;
        let body = json!({"at": now_ms.max(base.saturating_add(1)), "base": base, "data": change(data)});
        match timeout(WAIT, c.put_json(&path, &body)).await.map_err(|_| "timeout")?? {
            200..=299 => return Ok(()),
            409 => continue,
            404 => return Err("too_old"),
            _ => return Err("status"),
        }
    }
    Err("stale")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::DialErr;
    use std::net::SocketAddr;
    use tokio::net::{TcpListener, TcpStream};

    struct To(SocketAddr);

    impl Dial for To {
        async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
            TcpStream::connect(self.0).await.map(|t| Box::new(t) as rapp_conn::Pipe).map_err(|_| DialErr::Down("refused"))
        }
    }

    #[tokio::test]
    async fn edits_a_document_on_a_real_center() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let server = tokio::spawn(rapp_center::serve_with_log(rapp_center::Config::default(), l, rapp_center::Log::new(|_| {})));
        let mut c = open(&To(addr)).await.unwrap();
        assert_eq!(get_with(&mut c, "owner-seen").await, Ok((0, Value::Null)), "not there yet");
        edit_with(&mut c, "owner-seen", 5_000, &|d| {
            assert_eq!(d, Value::Null);
            json!({"v": 1, "by": {"a": 1}})
        })
        .await
        .unwrap();
        // A clock behind the stored one still writes after it.
        edit_with(&mut c, "owner-seen", 10, &|mut d| {
            d["by"]["b"] = json!(2);
            d
        })
        .await
        .unwrap();
        let (at, data) = get_with(&mut c, "owner-seen").await.unwrap();
        assert_eq!((at, data), (5_001, json!({"v": 1, "by": {"a": 1, "b": 2}})));
        server.abort();
    }

    /// A 409 comes with the document there. A picture's piece is far bigger than the rest of a reply: it is a 409 all the
    /// same (read again, change again), not a broken connection, and the connection goes on.
    #[tokio::test]
    async fn a_conflict_over_a_big_document_is_a_conflict() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let server = tokio::spawn(rapp_center::serve_with_log(rapp_center::Config::default(), l, rapp_center::Log::new(|_| {})));
        let mut c = open(&To(addr)).await.unwrap();
        let big = json!({"data": "A".repeat(240 * 1024)});
        let put = |at: u64, base: u64| json!({"at": at, "base": base, "data": big});
        assert_eq!(c.put_json("/prefs/v1/hfb-abcd2345-0123456789abcdef-0", &put(1, 0)).await, Ok(204));
        assert_eq!(c.put_json("/prefs/v1/hfb-abcd2345-0123456789abcdef-0", &put(2, 0)).await, Ok(409), "written since");
        assert_eq!(get_with(&mut c, "hfb-abcd2345-0123456789abcdef-0").await, Ok((1, big.clone())));
        server.abort();
    }
}
