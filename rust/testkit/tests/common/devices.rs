//! Devices that know each other: one that has another on its list and is logged in there, and one that the test plays.

use super::{a_addr, dial2, req2};
use rapp_conn::Pipe;
use rapp_net::line::{ok, read_json, write_json};
use rapp_net::quic::bi;
use rapp_service::Service;
use rapp_wire::{Identity, Key};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// The device at `home` knows `a`, whose id is `id`, as `mini` from now on, at `lan`, and has logged in to it.
pub async fn knows(home: &Path, a: &Service, id: &str, key: &Key, lan: &[String]) {
    lists(home, id, lan);
    let me = Identity::load_or_create(home, "device").unwrap();
    let r = req2(&dial2(a_addr(a), &me).await, &me, id, Some(key), json!({"op":"ping"})).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
}

/// The `hosts.json` in `home` has the one device `id`, named `mini`, at `lan`.
pub fn lists(home: &Path, id: &str, lan: &[String]) {
    std::fs::write(home.join("hosts.json"), json!([{"id": id, "name": "mini", "lan": lan}]).to_string()).unwrap();
}

pub type Served = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

/// A device `123456789` on 127.0.0.1 that lets everyone with `key` in and answers `ping`. `serve` gets every other request, the
/// stream at its reply, and the connection.
pub fn fake_device_with(key: &Key, serve: impl Fn(Value, Pipe, quinn::Connection) -> Served + Send + Sync + 'static) -> (String, quinn::Endpoint) {
    fake_device_as("123456789", "fake", key, serve)
}

/// The same, as the device `id` that calls itself `name`.
pub fn fake_device_as(
    id: &'static str,
    name: &'static str,
    key: &Key,
    serve: impl Fn(Value, Pipe, quinn::Connection) -> Served + Send + Sync + 'static,
) -> (String, quinn::Endpoint) {
    let me = Arc::new(Identity::generate().unwrap());
    let cfg = rapp_wire::tls::device_server_config(&me, &[rapp_wire::tls::ALPN_DEVICE]).unwrap();
    let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
    let (server, key, serve) = (ep.clone(), Arc::new(Key { relay: key.relay, root: key.root }), Arc::new(serve));
    tokio::spawn(async move {
        while let Some(incoming) = server.accept().await {
            let (me, key, serve) = (me.clone(), key.clone(), serve.clone());
            tokio::spawn(async move {
                let Ok(conn) = incoming.await else { return };
                let home = tempfile::tempdir().unwrap();
                let (paired, tries) = (rapp_conn::Paired::broken(home.path()), rapp_conn::Tries::new());
                let door = rapp_conn::Door { password: "", tries: &tries, wrong_delay: Duration::ZERO, generation: 0 };
                let mut greeted = false;
                while let Ok(pair) = conn.accept_bi().await {
                    let mut s: Pipe = Box::new(bi(pair));
                    if !greeted {
                        let facts = rapp_conn::quic_facts(&conn, &me.fp, rapp_conn::Role::Server).unwrap();
                        let who = rapp_conn::Me { id, name, key: Some(&key) };
                        if rapp_conn::hello_server(&mut s, &facts, &who, &paired, &door).await.is_err() {
                            return;
                        }
                        greeted = true;
                    }
                    let Ok(op) = read_json(&mut s).await else { return };
                    if op["op"] == "ping" {
                        let _ = write_json(&mut s, &ok(json!({}))).await;
                        let _ = s.shutdown().await;
                    } else {
                        tokio::spawn(serve(op, s, conn.clone()));
                    }
                }
            });
        }
    });
    (ep.local_addr().unwrap().to_string(), ep)
}
