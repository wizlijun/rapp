//! A real center service on 127.0.0.1 for the tests here, and a way to it that can be cut.

use crate::outbox::{Dial, DialErr};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::net::{TcpListener, TcpStream};

/// Reaches whatever address is set, or nothing.
#[derive(Clone, Default)]
pub(crate) struct To(pub Arc<Mutex<Option<SocketAddr>>>);

impl Dial for To {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        let addr = *self.0.lock().unwrap();
        let Some(addr) = addr else { return Err(DialErr::Down("refused")) };
        TcpStream::connect(addr).await.map(|t| Box::new(t) as rapp_conn::Pipe).map_err(|_| DialErr::Down("refused"))
    }
}

pub(crate) async fn center() -> (To, tokio::task::JoinHandle<anyhow::Result<()>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let h = tokio::spawn(rapp_center::serve_with_log(rapp_center::Config::default(), l, rapp_center::Log::new(|_| {})));
    (To(Arc::new(Mutex::new(Some(addr)))), h)
}

/// A made-up WebP of `len` bytes: its first twelve, then `fill`.
pub(crate) fn webp(fill: u8, len: usize) -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
    b.resize(len.max(12), fill);
    b
}
