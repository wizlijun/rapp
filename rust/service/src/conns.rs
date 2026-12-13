//! The device connections A has open, so a password change can end them all (device-password
//! spec §5.3): direct QUIC connections (`rapp/1` and `rapp/2`, registered as they are accepted,
//! before `auth` or the hello, so one still logging in is closed too) and the relayed streams the
//! relay pushes.
//!
//! A relayed stream is not cut by aborting its task: the requests on it (sessions, channels) end
//! with bookkeeping of their own. Instead the stream itself is wrapped ([`Conns::track`]); cutting
//! it makes every read and write fail, so whatever runs on it winds down the way it does when
//! the relay drops.

use rapp_conn::Pipe;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// The QUIC close code and reason for connections ended by a password change, shared with B's
/// hub (which tells the user why its session ended).
pub use rapp_conn::{CLOSE_PASSWORD, PASSWORD_CHANGED};

#[derive(Default)]
pub struct Conns {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    quic: Vec<quinn::Connection>,
    cuts: Vec<Weak<Switch>>,
}

impl Conns {
    /// A direct connection just accepted, before any check of who is calling.
    pub fn add_quic(&self, conn: &quinn::Connection) {
        let mut g = self.inner.lock().unwrap();
        g.quic.retain(|c| c.close_reason().is_none());
        g.quic.push(conn.clone());
    }

    /// `pipe` (a relayed stream), wrapped so [`Conns::close_all`] can cut it.
    pub fn track(&self, pipe: Pipe) -> Pipe {
        let sw = Arc::new(Switch::default());
        let mut g = self.inner.lock().unwrap();
        g.cuts.retain(|w| w.strong_count() > 0);
        g.cuts.push(Arc::downgrade(&sw));
        Box::new(Cut { inner: pipe, sw })
    }

    /// Ends every connection still open (a password change); how many there were.
    pub fn close_all(&self) -> usize {
        self.close_all_with(CLOSE_PASSWORD, PASSWORD_CHANGED)
    }

    /// [`Conns::close_all`] with another QUIC close code and reason.
    pub fn close_all_with(&self, code: u32, reason: &str) -> usize {
        let (quic, cuts) = {
            let mut g = self.inner.lock().unwrap();
            (std::mem::take(&mut g.quic), std::mem::take(&mut g.cuts))
        };
        let mut n = 0;
        for c in quic.into_iter().filter(|c| c.close_reason().is_none()) {
            c.close(code.into(), reason.as_bytes());
            n += 1;
        }
        for sw in cuts.iter().filter_map(Weak::upgrade) {
            sw.cut();
            n += 1;
        }
        n
    }
}

#[derive(Default)]
struct Switch {
    state: Mutex<SwitchState>,
}

#[derive(Default)]
struct SwitchState {
    cut: bool,
    read: Option<Waker>,
    write: Option<Waker>,
}

impl Switch {
    fn cut(&self) {
        let (r, w) = {
            let mut s = self.state.lock().unwrap();
            s.cut = true;
            (s.read.take(), s.write.take())
        };
        r.into_iter().chain(w).for_each(Waker::wake);
    }

    /// Err once cut; otherwise remembers `cx` (for reads or writes) so a cut wakes it.
    fn check(&self, cx: &Context<'_>, read: bool) -> io::Result<()> {
        let mut s = self.state.lock().unwrap();
        if s.cut {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, PASSWORD_CHANGED));
        }
        let slot = if read { &mut s.read } else { &mut s.write };
        if !slot.as_ref().is_some_and(|w| w.will_wake(cx.waker())) {
            *slot = Some(cx.waker().clone());
        }
        Ok(())
    }
}

struct Cut {
    inner: Pipe,
    sw: Arc<Switch>,
}

impl AsyncRead for Cut {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if let Err(e) = self.sw.check(cx, true) {
            return Poll::Ready(Err(e));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Cut {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if let Err(e) = self.sw.check(cx, false) {
            return Poll::Ready(Err(e));
        }
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Err(e) = self.sw.check(cx, false) {
            return Poll::Ready(Err(e));
        }
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Err(e) = self.sw.check(cx, false) {
            return Poll::Ready(Err(e));
        }
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn a_cut_ends_a_waiting_read_and_later_writes() {
        let conns = Conns::default();
        let (x, mut y) = duplex(1024);
        let mut p = conns.track(Box::new(x));
        y.write_all(b"hi").await.unwrap();
        let mut buf = [0u8; 2];
        p.read_exact(&mut buf).await.unwrap();
        let reader = tokio::spawn(async move {
            let e = p.read(&mut [0u8; 8]).await.unwrap_err();
            (e.kind(), p.write_all(b"x").await.unwrap_err().kind())
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(conns.close_all(), 1);
        assert_eq!(reader.await.unwrap(), (io::ErrorKind::ConnectionAborted, io::ErrorKind::ConnectionAborted));
        assert_eq!(conns.close_all(), 0, "forgotten once cut");
    }

    #[tokio::test]
    async fn dropped_streams_are_not_counted() {
        let conns = Conns::default();
        let (x, _y) = duplex(64);
        drop(conns.track(Box::new(x)));
        assert_eq!(conns.close_all(), 0);
    }
}
