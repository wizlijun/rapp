//! A real center service on 127.0.0.1 for the tests here, and a way to it that can be cut.

use crate::outbox::{Dial, DialErr};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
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

/// The same center service through a line that breaks once `left` bytes went up it, for good.
#[derive(Clone)]
pub(crate) struct Cut {
    pub to: SocketAddr,
    pub left: Arc<AtomicUsize>,
}

impl Dial for Cut {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        let (near, far) = tokio::io::duplex(1 << 20);
        let up = TcpStream::connect(self.to).await.map_err(|_| DialErr::Down("refused"))?;
        let left = self.left.clone();
        tokio::spawn(async move {
            let (mut nr, mut nw) = tokio::io::split(far);
            let (mut ur, mut uw) = up.into_split();
            let out = async {
                let mut buf = vec![0u8; 16 << 10];
                while let Ok(n) = nr.read(&mut buf).await {
                    let before = left.load(Ordering::SeqCst);
                    left.store(before.saturating_sub(n), Ordering::SeqCst);
                    if n == 0 || before < n || uw.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            };
            // Either end gone, both go.
            tokio::select! {
                () = out => {}
                _ = tokio::io::copy(&mut ur, &mut nw) => {}
            }
        });
        Ok(Box::new(near))
    }
}

/// A made-up WebP of `len` bytes: its first twelve, then `fill`.
pub(crate) fn webp(fill: u8, len: usize) -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
    b.resize(len.max(12), fill);
    b
}
